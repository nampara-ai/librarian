//! Some printed indexes send every locator to the same edge, like a table.
//! Only use this route when the page furniture identifies a book index and
//! two separate columns each supply their own strong locator evidence.
use super::{
    Evidence, IndexEntry, PageInput, Row, append_column, edge_entry, order, quantile, rows,
    separated_locator,
};

// On facing pages a running index title can alternate with the book title.
// Find it once per page, outside the column fitting pass.
pub(crate) fn titled(page: &PageInput, hidden: &[bool]) -> bool {
    if page.words.len() > 100_000 {
        return false;
    }
    let visible = || {
        page.words
            .iter()
            .zip(hidden)
            .filter(|(w, skip)| !**skip && !w.rotated && w.excluded.is_none())
    };
    let Some((title, _)) = visible().find(|(w, _)| {
        let b = w.bbox;
        let x = b.x + b.w * 0.5;
        x > 0.25 * page.width
            && x < 0.75 * page.width
            && b.cy() < 0.22 * page.height
            && w.text.trim().eq_ignore_ascii_case("index")
    }) else {
        return false;
    };
    !visible().any(|(w, _)| {
        !std::ptr::eq(title, w)
            && (w.bbox.cy() - title.bbox.cy()).abs() < 0.7 * title.bbox.h
            && w.text.contains(char::is_alphabetic)
    })
}

fn rail(mut ends: Vec<f32>, h: f32) -> Option<f32> {
    ends.sort_unstable_by(f32::total_cmp);
    let (len, i) = ends
        .iter()
        .enumerate()
        .map(|(i, &x)| (ends[i..].partition_point(|&r| r - x <= 1.3 * h), i))
        .max()?;
    (len >= 8).then(|| ends[i + len / 2])
}

struct Pair<'a> {
    page: &'a PageInput,
    h: f32,
    left: f32,
    right: f32,
}

impl Pair<'_> {
    fn label(&self, i: u32, right: f32) -> bool {
        let w = &self.page.words[i as usize];
        w.text.trim().eq_ignore_ascii_case("page") && (w.bbox.right() - right).abs() < 2. * self.h
    }

    // A short instruction above the column labels is still body text.
    // Require a printed folio at the margin, with at most a centered
    // uppercase running title on the same line.
    fn running_title(&self, row: &Row) -> bool {
        if row.y >= 0.10 * self.page.height || row.words.len() > 6 {
            return false;
        }
        let word = |&i: &u32| &self.page.words[i as usize];
        let folio = |i: &u32| {
            let s = word(i).text.trim();
            (1..=5).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())
        };
        let width = self.page.width;
        let title = match row.words.as_slice() {
            [a, rest @ ..] if folio(a) && word(a).bbox.right() < width * 0.25 => rest,
            [rest @ .., b] if folio(b) && word(b).bbox.x > width * 0.75 => rest,
            _ => return false,
        };
        let (Some(first), Some(last)) = (title.first(), title.last()) else {
            return true;
        };
        let middle = (word(first).bbox.x + word(last).bbox.right()) * 0.5;
        (0.35 * width..=0.65 * width).contains(&middle)
            && title
                .iter()
                .all(|i| word(i).text.trim().chars().all(char::is_uppercase))
    }

    fn headers(&self, band: &Row) -> bool {
        let [a, b] = *band.words.as_slice() else {
            return false;
        };
        let paired = self.label(a, self.left) && self.label(b, self.right);
        if paired {
            return true;
        }
        // Permit one damaged header only opposite an exact one. Never
        // correct it. The source tokens remain in the running line.
        let damaged = |id: u32, x: f32| {
            let w = &self.page.words[id as usize];
            let s = w.text.trim().to_ascii_lowercase();
            (w.bbox.right() - x).abs() < 2. * self.h
                && (3..=5).contains(&s.chars().count())
                && (s.starts_with("pa") || s.starts_with('p') && s.ends_with("ge"))
        };
        (self.label(a, self.left) && damaged(b, self.right))
            || (self.label(b, self.right) && damaged(a, self.left))
    }

    // The opening leaf can have explanatory prose first, followed by a
    // centered initial opposite a continuation in column two.
    fn opening(&self, row: &Row) -> Option<Vec<u32>> {
        let (&first, tail) = row.words.split_first()?;
        let letter = &self.page.words[first as usize];
        let s = letter.text.trim();
        let center = letter.bbox.x + 0.5 * letter.bbox.w;
        let span = self.right - self.left;
        if !s.starts_with(char::is_uppercase)
            || s.chars().count() != 1
            || ((self.left - center) / span - 0.5).abs() > 0.12
        {
            return None;
        }
        let mut heads = Vec::new();
        let mut subject = false;
        for &i in tail {
            let w = &self.page.words[i as usize];
            // Only the initial stands alone on the left. The right
            // column already has a subject, which may itself say “Page”.
            if self.label(i, self.left) && w.bbox.x > letter.bbox.right() + self.h {
                if !heads.is_empty() {
                    return None;
                }
                heads.push(i);
            } else if w.bbox.x <= self.left {
                return None;
            } else if w
                .text
                .chars()
                .filter(|c| c.is_alphabetic())
                .nth(2)
                .is_some()
            {
                subject = true
            }
        }
        subject.then_some(heads)
    }

    // Find a clear cut beyond the left set of position numbers. Small
    // page skew can move the bottom locators past their median edge.
    fn cut(&self, ids: &[u32]) -> Option<f32> {
        let mut cut = self.left + 0.35 * self.h;
        let limit = self.left + 1.6 * self.h;
        let mut near = ids
            .iter()
            .map(|&i| &self.page.words[i as usize])
            .filter(|w| {
                w.bbox.x < limit && w.bbox.right() > cut && w.text.contains(char::is_alphanumeric)
            })
            .collect::<Vec<_>>();
        near.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        for w in near {
            if w.bbox.x >= cut {
                // A narrow numeric token can fit wholly between the cut
                // and the left rail's tolerance. Its column is ambiguous.
                if w.bbox.right() <= limit && w.text.contains(|c: char| c.is_ascii_digit()) {
                    return None;
                }
                continue;
            }
            if w.text.contains(char::is_alphabetic) {
                return None;
            }
            cut = cut.max(w.bbox.right());
        }
        (cut <= limit).then_some(cut)
    }

    // A touching dash or a damaged digit can defeat a textual boundary.
    // A short number on the right rail separated by a clear gap still
    // ends its own line. This does not supply or repair a page number.
    fn spaced_locator(&self, row: &Row, edge: f32) -> bool {
        let mut body = row
            .words
            .iter()
            .rev()
            .copied()
            .filter(|&id| !mark(self.page, id, self.h, edge))
            .map(|i| &self.page.words[i as usize]);
        let (Some(last), Some(previous)) = (body.next(), body.next()) else {
            return false;
        };
        if (last.bbox.right() - edge).abs() > 1.5 * self.h
            || last.bbox.x - previous.bbox.right() <= 2. * self.h
        {
            return false;
        }
        let tail = last.text.trim().trim_end_matches(['.', ')']);
        tail.ends_with(|c: char| c.is_ascii_digit())
            || tail
                .strip_suffix(|c: char| c.is_ascii_alphabetic())
                .is_some_and(|digits| {
                    (2..=5).contains(&digits.len()) && digits.bytes().all(|d| d.is_ascii_digit())
                })
    }

    fn strong(&self, col: &[Row], right: f32) -> bool {
        let mut aligned = 0;
        let mut spaced = 0;
        let mut subjects = 0;
        for row in col {
            subjects += usize::from(row.text.contains(char::is_alphabetic));
            if (row.end - right).abs() > 1.5 * self.h
                || !row.text.ends_with(|c: char| c.is_ascii_digit())
            {
                continue;
            }
            aligned += 1;
            if row.words.windows(2).any(|p| {
                self.page.words[p[1] as usize].bbox.x - self.page.words[p[0] as usize].bbox.right()
                    > 2. * self.h
            }) {
                spaced += 1;
            }
        }
        aligned >= 8
            && aligned * 5 >= col.len() * 2
            && spaced * 2 >= aligned
            && subjects * 2 > col.len()
    }
}

fn mark(page: &PageInput, i: u32, h: f32, edge: f32) -> bool {
    let w = &page.words[i as usize];
    // Tiny outlying specks can be assigned a symbol by the OCR layer.
    // Preserve the slot without letting it set a locator's baseline.
    let outlier = w.bbox.x > edge + 0.5 * h && w.bbox.h < 0.5 * h && w.bbox.w < 0.5 * h;
    w.text.trim().chars().all(|c| {
        (outlier && c.is_ascii_punctuation())
            || matches!(c, '.' | '_' | '-' | '…' | '·' | '–' | '—')
            || (w.bbox.h < 0.6 * h && matches!(c, '\'' | '’' | '‘'))
    })
}

// A dot leader or a stray apostrophe may sit far off the text baseline.
// Fit the words first so that a tiny mark cannot split the line in two.
// Preserve the original slot even where there is no nearby text.
fn column_rows(page: &PageInput, ids: Vec<u32>, h: f32, edge: f32) -> Vec<Row> {
    let (body, marks): (Vec<_>, Vec<_>) = ids.into_iter().partition(|&i| !mark(page, i, h, edge));
    let mut bands = rows(page, body, h);
    if marks.is_empty() {
        return bands;
    }
    let centers = bands
        .iter()
        .map(|r| {
            let bottom = r
                .words
                .iter()
                .map(|&id| page.words[id as usize].bbox.cy())
                .fold(r.y, f32::max);
            (r.y + (bottom - r.y) * 0.5, r.divider(), r.words.len())
        })
        .collect::<Vec<_>>();
    let mut loose = Vec::new();
    let mut attached = vec![false; bands.len()];
    for i in marks {
        let word = &page.words[i as usize];
        let y = word.bbox.cy() - if word.text.contains('_') { 0.4 * h } else { 0. };
        let k = centers.partition_point(|&(v, _, _)| v < y);
        let distance = |index: usize| (centers[index].0 - y).abs();
        // When two lines are plausible, prefer the one with a gap
        // for the mark. Search the original sorted span, never the marks
        // appended during this pass.
        let collides = |j: usize| {
            let row = &bands[j].words[..centers[j].2];
            let middle = word.bbox.x + word.bbox.w * 0.5;
            let n = row.partition_point(|&id| page.words[id as usize].bbox.x <= middle);
            n != 0 && page.words[row[n - 1] as usize].bbox.right() > middle
        };
        let best = (k.saturating_sub(1)..(k + 1).min(centers.len()))
            .filter(|&j| distance(j) <= 0.9 * h && !centers[j].1)
            .min_by(|&a, &b| {
                collides(a)
                    .cmp(&collides(b))
                    .then_with(|| distance(a).total_cmp(&distance(b)))
            });
        if let Some(j) = best {
            bands[j].words.push(i);
            attached[j] = true;
        } else {
            loose.push(i);
        }
    }
    for (r, changed) in bands.iter_mut().zip(attached) {
        if changed {
            // The mark contributes its source slot, not a new lexical
            // suffix. Keep the measured line and its locator intact.
            order(page, &mut r.words);
        }
    }
    if !loose.is_empty() {
        bands.extend(rows(page, loose, h));
        bands.sort_by(|a, b| a.y.total_cmp(&b.y));
    }
    bands
}

// On a long run of subentries the parent may occupy only one line.
// A matching letter immediately above the first subject identifies that
// outer margin even when the usual low percentile falls among children.
fn outer_margin(col: &[Row], h: f32) -> f32 {
    let typical = quantile(col.iter().map(|r| r.x).collect(), 0.06);
    let [letter, subject, child, ..] = col else {
        return typical;
    };
    if letter.divider()
        && !letter.title()
        && !subject.divider()
        && !child.divider()
        && subject
            .text
            .get(..letter.text.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(&letter.text))
        && (1.0..=3.0).contains(&((typical - subject.x) / h))
        && child.x >= typical - 0.4 * h
        && (subject.y - letter.y) < 4.0 * h
        && (child.y - subject.y) < 2.6 * h
    {
        subject.x
    } else {
        typical
    }
}

// A small imprint can straddle the gutter. Skew sometimes breaks a
// single printed line into several bands. Check the gap above the whole
// line, then retain its words in horizontal order outside both columns.
fn trailing_notes(
    bands: &[Row],
    start: usize,
    page: &PageInput,
    h: f32,
) -> (usize, Vec<IndexEntry>) {
    let mut end = bands.len();
    let mut notes = Vec::new();
    while end > start + 1 {
        let y = bands[end - 1].y;
        let mut i = end - 1;
        while i > start && y - bands[i - 1].y <= h {
            i -= 1;
        }
        if i <= start || bands[i].y <= 0.78 * page.height || bands[i].y - bands[i - 1].y <= 3.6 * h
        {
            break;
        }
        let mut words = bands[i..end]
            .iter()
            .flat_map(|r| &r.words)
            .copied()
            .collect::<Vec<_>>();
        order(page, &mut words);
        // A band starts more than 0.62h below the last start. At most two
        // can occur in this window. Skew and tiny digits can split one
        // imprint into alternating fragments. Require the individual
        // boxes to sit side by side before interleaving the words.
        if let [a, b] = &bands[i..end]
            && words.windows(2).any(|pair| {
                let l = page.words[pair[0] as usize].bbox;
                let r = page.words[pair[1] as usize].bbox;
                l.right() > r.x || l.bottom() <= r.y || r.bottom() <= l.y
            })
        {
            notes.extend([b, a].into_iter().map(|r| edge_entry(r.clone())));
            end = i;
            continue;
        }
        let folio = words.len() == 1
            && page.words[words[0] as usize]
                .text
                .chars()
                .all(|c| c.is_ascii_digit());
        notes.push(IndexEntry {
            words,
            divider: false,
            depth: 0,
            note: true,
            running: folio,
        });
        end = i;
    }
    notes.reverse();
    (end, notes)
}

pub(super) fn project(page: &PageInput, bands: &[Row], h: f32) -> Option<Vec<IndexEntry>> {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for &i in bands.iter().flat_map(|row| &row.words) {
        let w = &page.words[i as usize];
        if !w.text.trim().ends_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let x = w.bbox.right();
        if (0.30 * page.width..0.62 * page.width).contains(&x) {
            left.push(x)
        } else if (0.72 * page.width..=page.width).contains(&x) {
            right.push(x)
        }
    }
    let left = rail(left, h)?;
    let right = rail(right, h)?;
    if right - left < 0.28 * page.width {
        return None;
    }
    let pair = Pair {
        page,
        h,
        left,
        right,
    };
    let mut out = Vec::new();
    let mut skip = Vec::new();
    let start = if let Some(k) = bands
        .iter()
        .position(|r| r.y < 0.18 * page.height && pair.headers(r))
    {
        for (i, row) in bands[..=k].iter().enumerate() {
            let mut entry = edge_entry(row.clone());
            // Keep extra introductory text above the labels as notes.
            entry.running = i == k || (i + 1 == k && pair.running_title(row));
            out.push(entry);
        }
        k + 1
    } else {
        let title = bands
            .iter()
            .position(|r| r.y < 0.22 * page.height && r.title())?;
        let (k, heads) = bands
            .iter()
            .enumerate()
            .skip(title + 1)
            .take_while(|(_, r)| r.y < 0.36 * page.height)
            .find_map(|(i, row)| pair.opening(row).map(|v| (i, v)))?;
        out.extend(bands[..k].iter().cloned().map(edge_entry));
        if !heads.is_empty() {
            skip = heads;
            out.push(IndexEntry {
                words: skip.clone(),
                depth: 0,
                divider: false,
                note: false,
                running: true,
            });
        }
        k
    };
    let (end, notes) = trailing_notes(bands, start, page, h);
    let ids = bands[start..end]
        .iter()
        .flat_map(|b| b.words.iter().copied())
        .filter(|i| !skip.contains(i))
        .collect::<Vec<_>>();
    let cut = pair.cut(&ids)?;
    let mut cols = [Vec::new(), Vec::new()];
    for id in ids {
        let b = page.words[id as usize].bbox;
        cols[usize::from(b.x + b.w * 0.5 >= cut)].push(id);
    }
    let mut evidence = Evidence::default();
    for (ids, edge) in cols.into_iter().zip([left, right]) {
        let col = column_rows(page, ids, h, edge);
        if !pair.strong(&col, edge) {
            return None;
        }
        let margin = outer_margin(&col, h);
        if !evidence.observe(page, &col, margin, h) {
            return None;
        }
        append_column(&mut out, col, margin, h, |r| {
            separated_locator(&r.text) || pair.spaced_locator(r, edge)
        });
    }
    if evidence.long_lines * 4 >= evidence.lines
        || evidence.years * 2 >= evidence.refs
        || (evidence.lists + evidence.see + evidence.letters < 2
            && (evidence.pairs < 4 || evidence.ordered * 4 < evidence.pairs * 3))
    {
        return None;
    }
    out.extend(notes);
    Some(out)
}
