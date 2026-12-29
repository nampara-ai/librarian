//! Printed lists of contents. An entry is a title, often a row of dots, and the
//! page on which the title stands. A title can run over several lines, of which
//! only the last has a page.

use super::geom::union_all;
use super::hierarchy::strip_leading_marker;
use super::reconstruct::normalized;
use super::text::{Ctx, Line, lines_from};
use super::{Element, OutlineItem, Rect, RegionKind, Role};
use std::collections::HashMap;

/// This many dots in a row lead from a title to its page.
const DOTS: u32 = 4;
const ENTRIES: usize = 4;

pub(super) struct Entry {
    pub lines: Vec<Line>,
    pub level: u8,
}

pub(super) struct Contents {
    pub rect: Rect,
    pub entries: Vec<Entry>,
}

/// A part of a printed line, up to a page or a wide gap.
struct Piece {
    line: Line,
    /// Its page, in the order in which pages are counted.
    folio: Option<i32>,
    dotted: bool,
    /// The left edge of the page.
    edge: f32,
}

impl Piece {
    fn only_folio(&self) -> bool {
        self.folio.is_some() && self.line.words.len() == 1 && !self.dotted
    }

    /// Whether it holds more numbers than words, its page left aside.
    fn figures(&self, ctx: &Ctx) -> bool {
        let count = |kind: fn(char) -> bool| {
            let words = self.line.words.iter();
            words
                .filter(|id| ctx.word(**id).text.contains(kind))
                .count()
        };
        let (words, numbers) = (
            count(char::is_alphabetic),
            count(|c: char| c.is_ascii_digit()),
        );
        words == 0 || numbers > words + usize::from(self.folio.is_some())
    }
}

fn dots(c: char) -> u32 {
    match c {
        '.' | '·' | '․' => 1,
        '‥' => 2,
        '…' | '⋯' => 3,
        _ => 0,
    }
}

/// Whether the word has letters or digits before its last dots, how many dots
/// these are, and what follows them.
fn parts(text: &str) -> (bool, u32, &str) {
    let tail = text.rfind(|c| dots(c) > 0).map_or(0, |at| {
        at + text[at..].chars().next().map_or(0, char::len_utf8)
    });
    let run = text[..tail].trim_end_matches(|c| dots(c) > 0);
    let count = text[run.len()..tail].chars().map(dots).sum();
    (!run.is_empty(), count, &text[tail..])
}

/// The place of a printed page in the order of the pages: small Roman numbers
/// first, then the others, and pages counted by chapter in the order of these.
fn folio(text: &str) -> Option<i32> {
    let number = |digits: &str, most: usize| {
        (1..=most).contains(&digits.len())
            && digits.bytes().all(|b| b.is_ascii_digit())
            && !(digits.len() > 1 && digits.starts_with('0') && most > 3)
    };
    if number(text, 4) {
        return text.parse().ok();
    }
    if let Some((chapter, page)) = text.split_once(['-', '–', '‑'])
        && number(page, 3)
    {
        let letter = chapter.len() == 1 && chapter.starts_with(|c: char| c.is_ascii_uppercase());
        let chapter = match chapter.parse::<i32>() {
            Ok(chapter) if number(chapter.to_string().as_str(), 2) => chapter,
            _ if letter => 100 + i32::from(chapter.as_bytes()[0]),
            _ => return None,
        };
        return Some(chapter * 1000 + page.parse::<i32>().ok()?);
    }
    let value = |c: char| match c.to_ascii_lowercase() {
        'i' => 1,
        'v' => 5,
        'x' => 10,
        'l' => 50,
        'c' => 100,
        _ => 0,
    };
    let one_case = text.chars().all(char::is_lowercase) || text.chars().all(char::is_uppercase);
    if !(1..=7).contains(&text.len()) || !one_case || text.chars().any(|c| value(c) == 0) {
        return None;
    }
    let values: Vec<i32> = text.chars().map(value).collect();
    let sum: i32 = (0..values.len())
        .map(|i| match values.get(i + 1) {
            Some(next) if *next > values[i] => -values[i],
            _ => values[i],
        })
        .sum();
    Some(sum - 1000)
}

/// `edges` are places at which the pages of a list end: there two dots are enough.
fn pieces(ctx: &Ctx, line: &Line, edges: &[f32]) -> Vec<Piece> {
    let size = line.size.max(1.0);
    let mut out = Vec::new();
    let mut open: Vec<u32> = Vec::new();
    let mut run = 0;
    let gap = |a: u32, b: u32| ctx.word(b).bbox.x - ctx.word(a).bbox.right();
    let finish = |open: &mut Vec<u32>, folio: Option<i32>, dotted: bool| {
        let edge = open.last().map_or(0.0, |id| ctx.word(*id).bbox.x);
        let line = Line::build(ctx, std::mem::take(open));
        Piece {
            line,
            folio,
            dotted,
            edge,
        }
    };
    for (at, &id) in line.words.iter().enumerate() {
        let text = ctx.word(id).text.as_str();
        let before = open.last().map(|last| gap(*last, id));
        let next = line.words.get(at + 1).map(|next| gap(id, *next));
        let (head, count, tail) = parts(text);
        run = if head { count } else { run + count };
        let right = ctx.word(id).bbox.right();
        let least = match edges.iter().any(|edge| (edge - right).abs() <= 0.3 * size) {
            true => 2,
            false => DOTS,
        };
        let page = folio(tail).filter(|_| {
            let far = before.is_none_or(|gap| gap >= 1.5 * size);
            // A number in front of the rest of the line counts the title.
            let last = !open.is_empty() || run >= DOTS || next.is_none();
            last && (run >= least || (count == 0 && far))
        });
        if page.is_some() && next.is_none_or(|gap| gap >= 0.8 * size) {
            open.push(id);
            let dotted = run >= DOTS;
            out.push(finish(&mut open, page, dotted));
            run = 0;
            continue;
        }
        let worded = open
            .iter()
            .flat_map(|id| ctx.word(*id).text.chars())
            .filter(|c| c.is_alphabetic())
            .count()
            >= 3;
        if worded && run == 0 && before.is_some_and(|gap| gap >= 4.0 * size) {
            out.push(finish(&mut open, None, false));
        }
        if !tail.is_empty() {
            run = 0;
        }
        open.push(id);
    }
    if !open.is_empty() {
        out.push(finish(&mut open, None, run >= DOTS));
    }
    // A number with more numbers behind it stands in a row of figures.
    let mut row = false;
    for at in 1..out.len() {
        let paged = out[at - 1].folio.is_some() && !out[at - 1].only_folio();
        row = (row || paged) && out[at].figures(ctx);
        if row {
            out[at - 1].folio = None;
            out[at].folio = None;
        }
    }
    out
}

/// "2.1", "4.", "IV.", "b)" or "Article 12" at the start of a title, with the
/// depth of a number in several parts.
fn label(text: &str) -> Option<u8> {
    let mut words = text.split_whitespace();
    let first = words.next()?;
    let bare = first.trim_end_matches(['.', ')', ':']);
    let marked = bare.len() < first.len();
    let numbers = bare.split('.').filter(|part| !part.is_empty());
    let numeric = bare.starts_with(|c: char| c.is_ascii_digit())
        && numbers
            .clone()
            .all(|part| part.len() <= 3 && part.bytes().all(|b| b.is_ascii_alphanumeric()));
    if numeric && bare.len() <= 14 {
        return Some(numbers.count().min(6) as u8);
    }
    let lettered = bare.starts_with(|c: char| c.is_ascii_uppercase())
        && bare.contains('.')
        && bare.len() <= 10
        && numbers
            .clone()
            .skip(1)
            .all(|part| part.bytes().all(|b| b.is_ascii_digit()));
    if lettered {
        return Some(numbers.count().min(6) as u8);
    }
    let short = marked && (bare.chars().count() == 1 || folio(bare).is_some_and(|n| n < 0));
    let second = words.next().unwrap_or("");
    let second = second.trim_end_matches(['.', ')', ':', '-', '–', '—']);
    let named = first.chars().filter(|c| c.is_alphabetic()).count() >= 3
        && first.starts_with(char::is_uppercase)
        && (second.len() <= 5 && second.starts_with(|c: char| c.is_ascii_digit())
            || folio(second).is_some_and(|n| n < 0) && second.starts_with(char::is_uppercase));
    (short || named).then_some(1)
}

const NAMES: [&str; 36] = [
    "contents",
    "tableofcontents",
    "listofcontents",
    "inhalt",
    "inhaltsverzeichnis",
    "inhaltsübersicht",
    "inhoud",
    "inhoudsopgave",
    "sommaire",
    "tabledesmatières",
    "tabledesmatieres",
    "índice",
    "indice",
    "índicegeneral",
    "contenido",
    "contenidos",
    "sumário",
    "conteúdo",
    "sommario",
    "indholdsfortegnelse",
    "indhold",
    "innehåll",
    "innehållsförteckning",
    "innhold",
    "innholdsfortegnelse",
    "sisällys",
    "sisällysluettelo",
    "spistreści",
    "obsah",
    "tartalom",
    "tartalomjegyzék",
    "cuprins",
    "содержание",
    "оглавление",
    "目次",
    "目录",
];

/// Whether a line is the heading of a list of contents.
pub(super) fn named(text: &str) -> bool {
    let letters: String = text
        .chars()
        .filter(|c| c.is_alphabetic())
        .flat_map(char::to_lowercase)
        .collect();
    NAMES.contains(&letters.as_str()) && text.chars().count() <= 40
}

/// The title of an entry, the number of dots behind it, and its page as printed.
fn split(entry: &str) -> Option<(&str, u32, &str)> {
    let start = entry.rfind(char::is_whitespace).map_or(0, |at| {
        at + entry[at..].chars().next().map_or(1, char::len_utf8)
    });
    let (_, _, tail) = parts(&entry[start..]);
    folio(tail)?;
    let page = entry.len() - tail.len();
    let title = entry[..page].trim_end_matches(|c: char| dots(c) > 0 || c.is_whitespace());
    let run = entry[title.len()..page].chars().map(dots).sum();
    (!title.is_empty()).then_some((title, run, tail))
}

/// An entry in Markdown: the dots before the page are cut to one mark.
pub(super) fn shortened(item: &str) -> String {
    let bare = item.trim_end_matches(['*', '_']);
    match split(bare) {
        Some((title, run, page)) if run >= DOTS => {
            format!("{title} … {page}{}", &item[bare.len()..])
        }
        _ => item.to_owned(),
    }
}

/// The entries as bookmarks. The printed number of a page and its place in the
/// file differ by the same amount in the whole document, or in a chapter that
/// counts its own pages. The titles that are found on their pages tell it.
pub(super) fn outline(elements: &[Element], pages: u32) -> Vec<OutlineItem> {
    let key = |text: &str| normalized(strip_leading_marker(text));
    let entries: Vec<(&Element, &str, i32)> = elements
        .iter()
        .filter(|e| e.contents)
        .filter_map(|e| split(&e.text).map(|(title, _, page)| (e, title, page)))
        .filter_map(|(e, title, page)| Some((e, title, folio(page)?)))
        .collect();
    if entries.len() < ENTRIES {
        return Vec::new();
    }
    let mut places: HashMap<String, Vec<u32>> = HashMap::new();
    for element in elements {
        let block = matches!(
            element.role,
            Role::Paragraph | Role::Heading | Role::ListItem
        );
        if block && !element.contents && element.text.len() <= 400 {
            places
                .entry(key(&element.text))
                .or_default()
                .push(element.page);
        }
    }
    let found = |title: &str| places.get(&key(title)).filter(|_| key(title).len() >= 4);
    let mut shifts: HashMap<i32, HashMap<i32, usize>> = HashMap::new();
    for (_, title, page) in &entries {
        let mut own: Vec<i32> = found(title)
            .into_iter()
            .flatten()
            .map(|at| *at as i32 - page)
            .collect();
        own.sort_unstable();
        own.dedup();
        for shift in own {
            *shifts
                .entry(page.div_euclid(1000))
                .or_default()
                .entry(shift)
                .or_default() += 1;
        }
    }
    let shift = |part: i32| {
        let best = shifts
            .get(&part)?
            .iter()
            .max_by_key(|(shift, votes)| (**votes, -shift.abs()))?;
        (*best.1 >= 3).then_some(*best.0)
    };
    entries
        .iter()
        .filter_map(|(element, title, page)| {
            let only = || match found(title)?.as_slice() {
                [first, rest @ ..] if rest.iter().all(|page| page == first) => Some(*first as i32),
                _ => None,
            };
            let part = page.div_euclid(1000);
            let at = shift(part).map(|shift| page + shift).or_else(only)?;
            (1..=pages as i32).contains(&at).then(|| OutlineItem {
                level: element.level.unwrap_or(1),
                title: (*title).to_owned(),
                page: at as u32,
                y: None,
            })
        })
        .collect()
}

/// The lists of contents among the words that are free.
pub(super) fn claim(ctx: &Ctx, free: &[bool]) -> Vec<Contents> {
    let ids: Vec<u32> = (0..ctx.page.words.len() as u32)
        .filter(|id| free[*id as usize] && !ctx.word(*id).rotated)
        .collect();
    // Most pages have no such list. Their words are looked at once.
    let known = |rect: &Rect| {
        ctx.page.regions.iter().flatten().any(|region| {
            region.kind == RegionKind::DocumentIndex && region.bbox.contains_center(rect)
        })
    };
    let ends = ids.iter().filter(|id| {
        let text = ctx.word(**id).text.as_str();
        folio(parts(text).2).is_some()
    });
    let ends = ends.count();
    if ends < ENTRIES {
        return Vec::new();
    }
    let lines = lines_from(ctx, &ids);
    let titled: Vec<Rect> = lines
        .iter()
        .filter(|line| line.words.len() <= 5 && named(&line.text(ctx)))
        .map(|line| line.bbox)
        .collect();
    let mut all: Vec<Piece> = (lines.iter())
        .flat_map(|line| pieces(ctx, line, &[]))
        .collect();
    let ends = all
        .iter()
        .filter(|piece| piece.folio.is_some() && piece.dotted);
    let ends = super::geom::cluster(ends.map(|end| end.line.bbox.right()).collect(), 1.0);
    let edges: Vec<f32> = (ends.iter().filter(|(_, pages)| *pages >= ENTRIES))
        .map(|(edge, _)| *edge)
        .collect();
    if !edges.is_empty() {
        let again = lines.iter().flat_map(|line| pieces(ctx, line, &edges));
        all = again.collect();
    }
    // The columns are the widths that entries cover together.
    let mut columns: Vec<(f32, f32)> = all
        .iter()
        .filter(|piece| piece.folio.is_some() && !piece.only_folio())
        .map(|piece| (piece.line.bbox.x, piece.line.bbox.right()))
        .collect();
    columns.sort_by(|a, b| a.0.total_cmp(&b.0));
    columns.dedup_by(|next, column| {
        let joined = next.0 <= column.1;
        if joined {
            column.1 = column.1.max(next.1);
        }
        joined
    });
    let mut out = Vec::new();
    for column in columns {
        let slack = 2.0 * ctx.stats.body;
        let (mut mine, others): (Vec<Piece>, Vec<Piece>) = all.into_iter().partition(|piece| {
            let bbox = &piece.line.bbox;
            let shared = bbox.right().min(column.1) - bbox.x.max(column.0);
            shared > 0.0 && bbox.x >= column.0 - slack && bbox.right() <= column.1 + slack
        });
        all = others;
        in_lines(&mut mine);
        out.extend(lists(ctx, abreast(ctx, mine), &titled, &known));
    }
    out
}

/// Puts pieces in the order of their lines, and those of one line from left to right.
fn in_lines(pieces: &mut [Piece]) {
    pieces.sort_by(|a, b| a.line.baseline.total_cmp(&b.line.baseline));
    let mut from = 0;
    while from < pieces.len() {
        let lowest = pieces[from].line.baseline + 0.3 * pieces[from].line.size;
        let level = pieces[from..].partition_point(|p| p.line.baseline <= lowest);
        let end = from + level.max(1);
        pieces[from..end].sort_by(|a, b| a.line.bbox.x.total_cmp(&b.line.bbox.x));
        from = end;
    }
}

/// Pieces of one line that a wide gap parted, where no page stands between.
fn abreast(ctx: &Ctx, pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for piece in pieces {
        match out.last_mut() {
            Some(left)
                if left.folio.is_none()
                    && (left.line.baseline - piece.line.baseline).abs() <= 0.3 * left.line.size =>
            {
                let mut words = std::mem::take(&mut left.line.words);
                words.extend(&piece.line.words);
                *left = Piece {
                    line: Line::build(ctx, words),
                    dotted: left.dotted || piece.dotted,
                    ..piece
                };
            }
            _ => out.push(piece),
        }
    }
    out
}

fn lists(
    ctx: &Ctx,
    pieces: Vec<Piece>,
    titled: &[Rect],
    known: &impl Fn(&Rect) -> bool,
) -> Vec<Contents> {
    let ends: Vec<&Piece> = pieces
        .iter()
        .filter(|piece| piece.folio.is_some() && !piece.only_folio())
        .collect();
    if ends.len() < ENTRIES {
        return Vec::new();
    }
    let mut steps: Vec<f32> = ends
        .windows(2)
        .map(|pair| pair[1].line.baseline - pair[0].line.baseline)
        .collect();
    let step = super::geom::median(&mut steps);
    let edge = ends.iter().map(|end| end.edge).fold(f32::MAX, f32::min);
    let rights = |piece: &Piece| piece.line.bbox.right();
    let right = ends.iter().map(|end| rights(end)).fold(0.0, f32::max);
    let left = ends
        .iter()
        .map(|end| end.line.bbox.x)
        .fold(f32::MAX, f32::min);
    let texts: Vec<String> = pieces.iter().map(|piece| piece.line.text(ctx)).collect();
    // Whether the title of one piece runs on in the next.
    let joins = |at: usize| {
        let (Some(this), Some(next)) = (pieces.get(at), pieces.get(at + 1)) else {
            return false;
        };
        let (one, two) = (&this.line, &next.line);
        let close = two.baseline - one.baseline
            <= (1.75 * one.size.max(two.size)).min(1.3 * step.max(one.size));
        if this.folio.is_some() || !close {
            return false;
        }
        // The dots begin on the line of the title. The next one has the others
        // or the page alone.
        let leads = this.dotted || texts[at].ends_with("..");
        let page = texts[at + 1].trim_end_matches(char::is_alphanumeric);
        if next.dotted && !page.contains(char::is_alphanumeric) {
            return leads;
        }
        if next.only_folio() {
            return leads || rights(next) >= right - one.size;
        }
        // The signs of "nº 3" count as small letters.
        let small = |c: char| c.is_lowercase() && !"ºª".contains(c);
        let capitals = |text: &str| !text.chars().any(small);
        let full = one.bbox.right() >= left + 0.6 * (edge - left);
        let lower = texts[at + 1].starts_with(char::is_lowercase);
        let hangs = label(&texts[at]).is_some() && two.bbox.x >= one.bbox.x + 0.8 * one.size;
        label(&texts[at + 1]).is_none()
            && !named(&texts[at])
            && one.bold == two.bold
            && (one.size - two.size).abs() <= 0.12 * one.size
            && (lower || capitals(&texts[at]) == capitals(&texts[at + 1]))
            && (full || lower || hangs)
    };
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for at in 0..pieces.len() {
        match groups.last_mut() {
            Some(group) if joins(at - 1) => group.push(at),
            _ => groups.push(vec![at]),
        }
    }
    let words = |group: &[usize]| {
        let letters = |at: &usize| texts[*at].chars().filter(|c| c.is_alphabetic()).count();
        group.iter().map(letters).sum::<usize>()
    };
    // A number by itself is that of the page on which the list stands.
    let end = |group: &[usize]| {
        let page = pieces[group[group.len() - 1]].folio;
        page.filter(|_| words(group) > 0)
    };
    // A list ends where several lines follow that have no page.
    let mut runs: Vec<Vec<&Vec<usize>>> = Vec::new();
    let mut without = usize::MAX;
    let mut below = f32::MIN;
    for group in &groups {
        let top = pieces[group[0]].line.baseline;
        let size = pieces[group[0]].line.size;
        if end(group).is_none() {
            without = without.saturating_add(1);
        } else if without <= 3 && top - below <= 8.0 * size.max(step / 2.0) {
            without = 0;
        } else {
            without = 0;
            runs.push(Vec::new());
        }
        if let Some(run) = runs.last_mut() {
            run.push(group);
        }
        below = pieces[group[group.len() - 1]].line.baseline;
    }
    let mut out = Vec::new();
    for mut run in runs {
        while run.last().is_some_and(|group| end(group).is_none()) {
            run.pop();
        }
        let ends: Vec<i32> = run.iter().filter_map(|group| end(group)).collect();
        if ends.len() < ENTRIES || ends.first() == ends.last() {
            continue;
        }
        let rising = ends.windows(2).filter(|pair| pair[0] <= pair[1]).count();
        let pages: Vec<&Piece> = run
            .iter()
            .map(|group| &pieces[group[group.len() - 1]])
            .filter(|piece| piece.folio.is_some())
            .collect();
        let dotted = run
            .iter()
            .filter(|group| end(group).is_some() && group.iter().any(|at| pieces[*at].dotted))
            .count();
        let rect = union_all(
            run.iter()
                .flat_map(|group| group.iter())
                .map(|at| pieces[*at].line.bbox),
        );
        let lettered = run
            .iter()
            .all(|group| end(group).is_none() || words(group) >= 2);
        let sound = if 5 * dotted >= 3 * ends.len() {
            4 * rising >= 3 * (ends.len() - 1)
        } else {
            let aligned = pages
                .iter()
                .filter(|page| rights(page) >= right - 0.8 * page.line.size);
            let headed = titled.iter().any(|title| {
                title.bottom() <= rect.y + 1.0 && rect.y - title.bottom() <= 12.0 * ctx.stats.body
            });
            (headed || known(&rect))
                && 10 * rising >= 9 * (ends.len() - 1)
                && 5 * aligned.count() >= 4 * pages.len()
        };
        if !sound || !lettered {
            continue;
        }
        out.push(Contents {
            rect,
            entries: levels(&run, &pieces, &texts),
        });
    }
    out
}

/// The depth of each entry: by the parts of its number, or by how far it is set in.
fn levels(run: &[&Vec<usize>], pieces: &[Piece], texts: &[String]) -> Vec<Entry> {
    let depths: Vec<Option<u8>> = run.iter().map(|group| label(&texts[group[0]])).collect();
    let numbered = {
        let mut known: Vec<u8> = depths.iter().flatten().copied().collect();
        let many = 2 * known.len() >= run.len();
        known.sort_unstable();
        known.dedup();
        many && known.len() > 1
    };
    let mut stops: Vec<f32> = run
        .iter()
        .map(|group| pieces[group[0]].line.bbox.x)
        .collect();
    stops.sort_by(f32::total_cmp);
    let slack = 0.8 * pieces[run[0][0]].line.size;
    stops.dedup_by(|next, stop| *next - *stop <= slack);
    run.iter()
        .zip(depths)
        .map(|(group, depth)| {
            let x = pieces[group[0]].line.bbox.x;
            let set_in = stops.iter().filter(|stop| **stop <= x).count().clamp(1, 6) as u8;
            Entry {
                lines: group.iter().map(|at| pieces[*at].line.clone()).collect(),
                level: if numbered { depth.unwrap_or(1) } else { set_in },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_told_from_other_numbers_and_the_dots_before_them_are_cut() {
        let places = ["iv", "7", "112", "A-3", "2-14"].map(folio);
        assert_eq!(
            places,
            [Some(-996), Some(7), Some(112), Some(165_003), Some(2014)]
        );
        for text in ["1.5", "$4", "12345", "mix", "a", ""] {
            assert_eq!(folio(text), None, "{text}");
        }
        let short = [
            ("- 2.1 Scope . . . . . . . 7", "- 2.1 Scope … 7"),
            ("- **Annex B........12**", "- **Annex B … 12**"),
            ("- Notes ………… iv", "- Notes … iv"),
            ("- Wait... 5", "- Wait... 5"),
            ("- Name ..........", "- Name .........."),
        ];
        for (item, want) in short {
            assert_eq!(shortened(item), want);
        }
    }

    /// Each piece is level with the next one, but the first is not level with the last.
    #[test]
    fn a_drift_of_the_baselines_gives_lines_in_order() {
        let piece = |at: usize| Piece {
            line: Line {
                words: Vec::new(),
                bbox: Rect::new(((at * 7) % 5) as f32 * 90.0, 0.0, 80.0, 8.0),
                baseline: 100.0 + 2.0 * at as f32,
                size: 8.0,
                bold: false,
                italic: false,
                mono: false,
                ocr_typography: false,
                chars: 0,
                tokens: 0,
                drop_cap: false,
            },
            folio: None,
            dotted: false,
            edge: 0.0,
        };
        let mut pieces: Vec<Piece> = (0..60).rev().map(piece).collect();
        in_lines(&mut pieces);
        for (line, pair) in pieces.chunks(2).enumerate() {
            let (left, right) = (&pair[0].line, &pair[1].line);
            assert!(left.bbox.x < right.bbox.x);
            assert_eq!(left.baseline.min(right.baseline), 100.0 + 4.0 * line as f32);
        }
    }
}
