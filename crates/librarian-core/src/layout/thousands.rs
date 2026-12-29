//! A number whose thousands are separated by a space is one number.
//!
//! Many countries print "1 370.53", and the file then holds two words. A column
//! border must not run between them. The page is laid out with such a number as
//! one word; the elements then name the words of the file again.
use super::geom::union_all;
use super::text::{DocStats, word_baseline, word_size};
use super::{Element, Exclusion, PageInput, Word};
use std::collections::{HashMap, HashSet};

/// How far a gap may exceed the word space of its type, in type sizes. Boxes
/// follow the ink, and a "1" stands loosely in the width of a figure.
const LOOSE: f32 = 0.2;

pub(super) struct Joined {
    pub page: PageInput,
    /// The words of the file that each word of `page` stands for.
    sources: Vec<Vec<u32>>,
    /// The word of `page` for each word of the file.
    places: Vec<u32>,
}

/// "1", "-25", "(3", "R25", "US$1": how the first group may look.
fn opens(text: &str) -> bool {
    let bare = text.trim_start_matches(['(', '-', '−', '–', '+']);
    let digits = bare.trim_start_matches(|c: char| !c.is_ascii_digit());
    let sign = &bare[..bare.len() - digits.len()];
    let money = sign.is_empty()
        || sign == "R"
        || sign.ends_with(['$', '€', '£', '¥', '₹', '₽', '₺', '₴']) && sign.chars().count() <= 3;
    money
        && (1..=3).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !digits.starts_with('0')
}

/// "370", "370.53", "370,5)": how the last group may look.
fn closes(text: &str) -> bool {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    if digits(text) != 3 {
        return false;
    }
    let rest = &text[3..];
    let rest = match rest.strip_prefix(['.', ',']) {
        // Three digits behind the sign are another group: "5 370,000" is no number.
        Some(part) if digits(part) == 3 => return false,
        Some(part) => &part[digits(part)..],
        None => rest,
    };
    rest.chars().count() <= 3 && !rest.contains(|c: char| c.is_ascii_digit() || c == '/')
}

fn group(text: &str) -> bool {
    text.len() == 3 && text.bytes().all(|b| b.is_ascii_digit())
}

fn number(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit()) && !text.contains(char::is_alphabetic)
}

/// How many words, from the first on, are one number: 1 when it stands alone.
/// `gaps` holds the space behind each word and `space` the usual word space of
/// the type, both in type sizes. The caller looks at the word before the first:
/// further figures there, as in "20 11 48 370.00", mean another kind of number.
fn length(texts: &[&str], gaps: &[f32], space: f32) -> usize {
    let near = |at: usize| {
        gaps.get(at)
            .is_some_and(|gap| *gap > 0.05 && *gap <= space + LOOSE)
    };
    if !texts.first().is_some_and(|text| opens(text)) {
        return texts.len().min(1);
    }
    let mut end = 1;
    while end < texts.len()
        && near(end - 1)
        && (end == 1 || group(texts[end - 1]))
        && closes(texts[end])
    {
        end += 1;
    }
    let further =
        end < texts.len() && near(end - 1) && number(texts[end - 1]) && number(texts[end]);
    if further { 1 } else { end }
}

fn plain(word: &Word) -> bool {
    word.excluded.is_none()
        && !word.rotated
        && word.bbox.finite()
        && word.superscript_start.is_none()
        && word.scripts.is_empty()
}

fn alike(a: &Word, b: &Word) -> bool {
    a.font == b.font
        && (a.size - b.size).abs() < 0.05 * word_size(a)
        && a.origin == b.origin
        && a.hidden == b.hidden
        && a.tag == b.tag
        && a.marks == b.marks
        && a.leftward == b.leftward
}

fn gap(page: &PageInput, a: u32, b: u32) -> f32 {
    page.words[b as usize].bbox.x - page.words[a as usize].bbox.right()
}

/// The words of each printed line from left to right.
fn rows(page: &PageInput) -> Vec<Vec<u32>> {
    let mut words: Vec<(f32, f32, u32)> = (0u32..)
        .zip(&page.words)
        .filter(|(_, word)| plain(word))
        .map(|(id, word)| (word_baseline(word), word_size(word), id))
        .collect();
    words.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    let mut rows: Vec<Vec<u32>> = Vec::new();
    let mut anchor = f32::MIN;
    for (baseline, size, id) in words {
        match rows.last_mut() {
            Some(row) if baseline - anchor <= 0.2 * size => row.push(id),
            _ => {
                anchor = baseline;
                rows.push(vec![id]);
            }
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| {
            let left = |id: u32| page.words[id as usize].bbox.x;
            left(*a).total_cmp(&left(*b))
        });
    }
    rows
}

/// The runs of words that are one number each, from left to right.
pub(crate) fn numbers(page: &PageInput, stats: &DocStats) -> Vec<Vec<u32>> {
    if !page.words.iter().any(|word| closes(&word.text)) {
        return Vec::new();
    }
    let rows = rows(page);
    let text = |id: u32| page.words[id as usize].text.as_str();
    let near = |a: u32, b: u32| {
        let word = &page.words[a as usize];
        let gap = gap(page, a, b) / word_size(word);
        gap > 0.05 && gap <= stats.space(word.font) + LOOSE
    };
    let mut found: Vec<Vec<u32>> = Vec::new();
    // Where figures stand a word space apart and are not one number.
    let mut apart: Vec<f32> = Vec::new();
    let middle = |a: u32, b: u32| page.words[a as usize].bbox.right() + gap(page, a, b) / 2.0;
    for row in &rows {
        let mut at = 0;
        while at + 1 < row.len() {
            let mut end = at + 1;
            if opens(text(row[at])) {
                let first = &page.words[row[at] as usize];
                let own = row[at..]
                    .iter()
                    .take_while(|id| alike(first, &page.words[**id as usize]));
                let own: Vec<u32> = own.copied().collect();
                let texts: Vec<&str> = own.iter().map(|id| text(*id)).collect();
                let gaps: Vec<f32> = own
                    .windows(2)
                    .map(|pair| gap(page, pair[0], pair[1]) / word_size(first))
                    .collect();
                end = at + length(&texts, &gaps, stats.space(first.font));
            }
            let touches = |a: u32, b: u32| near(a, b) && number(text(a)) && number(text(b));
            let alone = (at == 0 || !touches(row[at - 1], row[at]))
                && (end == row.len() || !touches(row[end - 1], row[end]));
            // Between two words it is part of a sentence or an address, as in "Room 2
            // 235 Main Street". "2 500 people" at the start of a line can be a list item.
            let written = |a: u32, b: u32, word: u32| {
                near(a, b) && text(word).chars().filter(|c| c.is_alphabetic()).count() > 3
            };
            let prose = (at == 0 || written(row[at - 1], row[at], row[at - 1]))
                && end < row.len()
                && written(row[end - 1], row[end], row[end]);
            if end > at + 1 && alone && !prose {
                found.push(row[at..end].to_vec());
            } else {
                end = at + 1;
                if touches(row[at], row[end]) {
                    apart.push(middle(row[at], row[end]));
                }
            }
            at = end;
        }
    }
    // Two columns can stand as close as two words. In some row the left one
    // then holds more than three digits, or the right one other than three.
    let size = |id: u32| word_size(&page.words[id as usize]);
    let places: Vec<f32> = found.iter().map(|run| middle(run[0], run[1])).collect();
    found
        .into_iter()
        .zip(&places)
        .filter(|(run, place)| {
            let beside = |all: &[f32]| {
                let reach = 0.6 * size(run[0]);
                all.iter().filter(|x| (*x - *place).abs() < reach).count()
            };
            4 * beside(&apart) < beside(&places)
        })
        .map(|(run, _)| run)
        .collect()
}

/// The numbers of every page that are printed with a space inside, as the ids of their words.
pub(crate) fn numbers_of(pages: &[PageInput]) -> Vec<Vec<Vec<u32>>> {
    let stats = DocStats::measure(pages.iter());
    pages.iter().map(|page| numbers(page, &stats)).collect()
}

/// The page with every such number as one word, when there is one.
pub(super) fn joined(page: &PageInput, stats: &DocStats) -> Option<Joined> {
    let mut named: HashSet<u32> = page
        .list_markers
        .iter()
        .flat_map(|marker| [marker.first, marker.body])
        .collect();
    for chart in &page.charts {
        chart.clone().revise(|words| named.extend(words.iter()));
    }
    let mut runs = numbers(page, stats);
    runs.retain(|run| !run.iter().any(|id| named.contains(id)));
    if runs.is_empty() {
        return None;
    }
    // In a table whose cells name their words, the number goes where its last part is.
    let homes: HashMap<u32, u32> = runs.iter().map(|r| (r[r.len() - 1], r[0])).collect();
    let mut leads: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut rest: HashSet<u32> = HashSet::new();
    for run in runs {
        rest.extend(&run[1..]);
        leads.insert(run[0], run);
    }
    let mut own = page.clone();
    let mut places = vec![0; page.words.len()];
    let mut sources = Vec::with_capacity(page.words.len());
    own.words.clear();
    let joined: HashSet<u32> = leads.keys().copied().collect();
    for (id, word) in (0u32..).zip(&page.words) {
        if rest.contains(&id) {
            continue;
        }
        let run = leads.remove(&id).unwrap_or_else(|| vec![id]);
        let mut word = word.clone();
        if run.len() > 1 {
            let parts = || run.iter().map(|id| &page.words[*id as usize]);
            word.text = parts()
                .map(|p| p.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            word.bbox = union_all(parts().map(|p| p.bbox));
            word.confidence = parts().map(|p| p.confidence).fold(1.0, f32::min);
            word.corroborated = parts().all(|p| p.corroborated);
            word.reread = parts().any(|p| p.reread);
            word.hyphen = parts().any(|p| p.hyphen);
        }
        for id in &run {
            places[*id as usize] = own.words.len() as u32;
        }
        own.words.push(word);
        sources.push(run);
    }
    for word in &mut own.words {
        if let Some(Exclusion::OcrConflict(id)) = &mut word.excluded {
            *id = places.get(*id as usize).copied().unwrap_or(*id);
        }
    }
    for marker in &mut own.list_markers {
        for id in [&mut marker.first, &mut marker.body] {
            *id = places.get(*id as usize).copied().unwrap_or(*id);
        }
    }
    let moved = |words: &mut Vec<u32>| {
        for id in words {
            *id = places.get(*id as usize).copied().unwrap_or(*id);
        }
    };
    for chart in &mut own.charts {
        chart.revise(moved);
    }
    let shapes = own
        .regions
        .iter_mut()
        .flatten()
        .filter_map(|region| region.table.as_mut());
    for cell in shapes.flat_map(|shape| &mut shape.cells) {
        cell.words
            .retain(|id| !joined.contains(id) && !rest.contains(id) || homes.contains_key(id));
        for id in &mut cell.words {
            *id = homes.get(id).copied().unwrap_or(*id);
        }
        moved(&mut cell.words);
    }
    Some(Joined {
        page: own,
        sources,
        places,
    })
}

impl Joined {
    /// The word of the file that a word of the joined page begins with.
    pub(super) fn first(&self, word: u32) -> u32 {
        self.sources[word as usize][0]
    }

    /// Names the words of the joined page for words of the file.
    pub(super) fn enter(&self, words: &mut Vec<u32>) {
        for id in words.iter_mut() {
            *id = self.places[*id as usize];
        }
        words.dedup();
    }

    /// Names the words of the file for words of the joined page.
    pub(super) fn leave(&self, words: &mut Vec<u32>) {
        let own = words.iter().flat_map(|id| &self.sources[*id as usize]);
        *words = own.copied().collect();
    }

    /// Names the words of the file, `words`, again.
    pub(super) fn restore(&self, element: &mut Element, words: &[Word]) {
        let restore = |words: &mut Vec<u32>| self.leave(words);
        restore(&mut element.words);
        for cell in &mut element.cells {
            restore(&mut cell.words);
        }
        if let Some(chart) = &mut element.chart {
            chart.revise(restore);
        }
        if let Some(formula) = &mut element.formula {
            formula.rename(&self.sources, words);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Rect;

    /// Lines of words, each with the gap before it in type sizes.
    fn read(lines: &[&[(f32, &str)]]) -> Vec<String> {
        let mut words = Vec::new();
        for (row, line) in lines.iter().enumerate() {
            let mut x = 50.0;
            for (gap, text) in *line {
                let width = 5.0 * text.chars().count() as f32;
                x += 10.0 * gap;
                words.push(Word {
                    text: (*text).into(),
                    bbox: Rect::new(x, 43.0 + 20.0 * row as f32, width, 7.0),
                    size: 10.0,
                    baseline: 50.0 + 20.0 * row as f32,
                    ..Default::default()
                });
                x += width;
            }
        }
        let page = PageInput {
            width: 612.0,
            height: 792.0,
            words,
            ..Default::default()
        };
        let stats = DocStats::measure(std::iter::once(&page));
        let Some(joined) = joined(&page, &stats) else {
            return Vec::new();
        };
        let words = joined.page.words.iter().map(|w| w.text.clone());
        words.filter(|text| text.contains(' ')).collect()
    }

    #[test]
    fn only_one_number_with_spaces_is_one_word() {
        let kit: &[(f32, &str)] = &[(0.0, "Kit"), (3.0, "7"), (3.0, "1"), (0.3, "370.53")];
        let total: &[(f32, &str)] = &[(0.0, "Total"), (5.0, "R25"), (0.3, "083.76"), (0.3, "CR")];
        let large: &[(f32, &str)] = &[(0.0, "Sum"), (4.0, "-1"), (0.4, "234"), (0.3, "567,89")];
        assert_eq!(
            read(&[kit, total, large]),
            ["1 370.53", "R25 083.76", "-1 234 567,89"]
        );
        // A note before an amount, a year, another way to group, an article
        // number, and a number that is one word already.
        let others = [
            ("5", 1.0, "370"),
            ("2023", 0.3, "370"),
            ("5", 0.3, "370,000"),
            ("M12", 0.3, "100"),
            ("7", 0.3, "1\u{a0}370.53"),
            ("1\u{202f}370", 0.3, "370.53"),
        ];
        for (left, gap, right) in others {
            assert!(read(&[&[(0.0, "Line"), (3.0, left), (gap, right)]]).is_empty());
        }
        // The last figures of a bank code are no thousands of the amount after them.
        let code: &[(f32, &str)] = &[(0.0, "20"), (0.3, "11"), (0.3, "48"), (0.3, "370.00")];
        assert!(read(&[code]).is_empty());
        let place: &[(f32, &str)] = &[
            (0.0, "Corner"),
            (0.3, "2"),
            (0.4, "235"),
            (0.3, "Main"),
            (0.3, "Street"),
        ];
        assert!(read(&[place]).is_empty());
        // Two columns a word space apart: one row shows that the left one is no group.
        assert!(
            read(&[
                &[(0.0, "Bolt"), (3.0, "2"), (0.3, "100")],
                &[(0.0, "Lamp"), (2.5, "15"), (0.3, "250")],
                &[(0.0, "Belt"), (1.5, "1024"), (0.3, "380")],
            ])
            .is_empty()
        );
    }
}
