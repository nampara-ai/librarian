use super::vision;
use crate::structure::markup;
use unicode_normalization::char::is_combining_mark;

const SPARE: f32 = 6.0;
const HELD: f32 = 0.4;
const MOST_STEPS: usize = 1 << 26;
const FEW: usize = 12;
const MANY: usize = 50;
const AGREED: f32 = 0.8;
const PROVEN: f32 = 0.95;
const NEAR: usize = 12;
const LETTER: u32 = 4;
const BLANK: u32 = 6;
const SKIP: u32 = 3;

pub struct Printed {
    pub place: [f32; 4],
    pub letters: Vec<(char, bool)>,
    pub foreign: bool,
}

impl Printed {
    fn height(&self) -> f32 {
        self.place[3] - self.place[1]
    }

    fn middle(&self) -> f32 {
        (self.place[1] + self.place[3]) / 2.0
    }
}

struct Piece {
    place: [f32; 4],
    cells: Vec<String>,
    table: bool,
}

fn pieces(reading: &str) -> Vec<Piece> {
    markup::blocks(reading)
        .into_iter()
        .filter(|block| !block.label.ends_with("image"))
        .map(|block| {
            let table = block.label == "table";
            let cells: Vec<String> = if table {
                let fields = markup::fields(block.body, false);
                fields.into_iter().map(|field| field.text).collect()
            } else if block.body.starts_with("$$") {
                let body = block.body.replace("$$", " ").replace('\n', " ");
                vec![format!("\\[{body}\\]")]
            } else {
                block.body.lines().map(bare).collect()
            };
            Piece {
                place: block.corners,
                cells: cells.iter().map(|cell| vision::plain(cell)).collect(),
                table,
            }
        })
        .map(|mut piece| {
            piece.cells.retain(|cell| !cell.is_empty());
            piece
        })
        .filter(|piece| !piece.cells.is_empty())
        .collect()
}

fn bare(line: &str) -> String {
    let line = line.trim();
    let titled = line.trim_start_matches('#');
    let line = if titled.starts_with(' ') {
        titled
    } else {
        line
    };
    let line = line.trim_start();
    let line = ["- ", "* ", "+ "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
        .unwrap_or(line);
    [
        ("<br>", " "),
        ("**", ""),
        ("&dollar;", "\\$"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(line.to_owned(), |line, (from, to)| line.replace(from, to))
}

pub fn fold(c: char) -> char {
    match c {
        '\n' | '\u{a0}' => ' ',
        '\u{2018}' | '\u{2019}' | '`' | '´' => '\'',
        '\u{201c}' | '\u{201d}' | '«' | '»' => '"',
        '\u{2010}'..='\u{2014}' | '\u{2212}' => '-',
        '。' => '.',
        '\u{ff01}'..='\u{ff5e}' => fold(char::from_u32(c as u32 - 0xfee0).unwrap_or(c)),
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

pub fn unspaced(c: char) -> bool {
    matches!(c as u32,
        0x0e00..=0x0eff | 0x1000..=0x109f | 0x1780..=0x17ff | 0x3040..=0x30ff
        | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff)
}

pub fn parts(a: char, b: char) -> bool {
    !is_combining_mark(b) && (unspaced(a) || unspaced(b))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link {
    Same,
    Changed,
    Absent,
}

pub fn paired(ours: &[char], read: &[char]) -> Vec<(usize, Link)> {
    let (rows, columns) = (ours.len(), read.len());
    let wide = columns + 1;
    let mut moves = vec![0u8; (rows + 1) * wide];
    let mut last: Vec<u32> = (0..wide as u32).map(|at| at * SKIP).collect();
    for step in &mut moves[1..wide] {
        *step = 2;
    }
    let mut next = vec![0u32; wide];
    for (row, a) in ours.iter().enumerate() {
        next[0] = last[0] + SKIP;
        moves[(row + 1) * wide] = 1;
        for (column, b) in read.iter().enumerate() {
            let price = if a == b {
                0
            } else if *a == ' ' || *b == ' ' {
                BLANK
            } else {
                LETTER
            };
            let (over, down, along) = (
                last[column] + price,
                last[column + 1] + SKIP,
                next[column] + SKIP,
            );
            let least = over.min(down).min(along);
            next[column + 1] = least;
            moves[(row + 1) * wide + column + 1] = if least == over {
                0
            } else if least == down {
                1
            } else {
                2
            };
        }
        std::mem::swap(&mut last, &mut next);
    }
    let (mut row, mut column) = (rows, columns);
    let mut out = vec![(0, Link::Absent); rows];
    while row > 0 {
        match moves[row * wide + column] {
            2 => column -= 1,
            1 => {
                row -= 1;
                out[row] = (column, Link::Absent);
            }
            _ => {
                row -= 1;
                column -= 1;
                let same = ours[row] == read[column];
                out[row] = (column, if same { Link::Same } else { Link::Changed });
            }
        }
    }
    out
}

fn ordered(lines: &[Printed], members: &mut [usize]) {
    members.sort_by(|&a, &b| lines[a].middle().total_cmp(&lines[b].middle()));
    let mut from = 0;
    while from < members.len() {
        let first = &lines[members[from]];
        let reach = first.middle() + 0.5 * first.height();
        let more = members[from..]
            .iter()
            .take_while(|&&at| lines[at].middle() < reach)
            .count();
        let row = &mut members[from..from + more.max(1)];
        row.sort_by(|&a, &b| lines[a].place[0].total_cmp(&lines[b].place[0]));
        from += more.max(1);
    }
}

fn parted(read: &[char], from: usize, to: usize, near: usize) -> Option<usize> {
    let away = |at: &usize| at.abs_diff(near);
    let every = |mark: fn(char) -> bool| (from..to).filter(move |&at| mark(read[at]));
    every(|c| c == '\n')
        .min_by_key(away)
        .or_else(|| every(char::is_whitespace).min_by_key(away))
}

fn spaced(text: &[char]) -> bool {
    let blanks = text.iter().filter(|c| c.is_whitespace()).count();
    blanks * 16 >= text.len()
}

#[derive(Default)]
struct Laid {
    texts: Vec<(usize, String)>,
    known: usize,
    agreed: usize,
}

fn laid(lines: &[Printed], members: &[usize], piece: &Piece) -> Laid {
    let read: Vec<char> = piece.cells.join("\n").chars().collect();
    let mut ours: Vec<char> = Vec::new();
    let mut sure: Vec<bool> = Vec::new();
    let mut ends = Vec::with_capacity(members.len());
    for &at in members {
        if !ends.is_empty() {
            ours.push(' ');
            sure.push(false);
        }
        for &(letter, known) in &lines[at].letters {
            ours.push(fold(letter));
            sure.push(known && letter.is_alphanumeric());
        }
        ends.push(ours.len());
    }
    if ours.is_empty() || ours.len() * read.len() > MOST_STEPS {
        return Laid::default();
    }
    let folded: Vec<char> = read.iter().map(|&c| fold(c)).collect();
    let pairs = paired(&ours, &folded);
    let known = sure.iter().filter(|known| **known).count();
    let agreed = pairs
        .iter()
        .zip(&sure)
        .filter(|((_, link), known)| *link == Link::Same && **known)
        .count();
    if known >= FEW && (agreed as f32) < AGREED * known as f32 {
        return Laid {
            texts: Vec::new(),
            known,
            agreed,
        };
    }
    let words = spaced(&read);
    let mut cuts = vec![0];
    let mut hyphens = vec![false];
    for (at, &end) in ends.iter().enumerate().take(ends.len() - 1) {
        let begun = if at == 0 { 0 } else { ends[at - 1] + 1 };
        let held = |range: std::ops::Range<usize>| {
            range.filter(|&i| pairs[i].1 == Link::Same && ours[i] != ' ')
        };
        let floor = cuts[at];
        let from = held(begun..end)
            .next_back()
            .map_or(floor, |i| pairs[i].0 + 1);
        let to = held(end + 1..ends[at + 1])
            .next()
            .map_or(read.len(), |i| pairs[i].0);
        let (from, to) = (from.max(floor), to.max(floor));
        let near = pairs[end].0.clamp(from.min(to), to.max(from));
        let inside = |at: usize| read.get(at).is_some_and(|c| c.is_alphabetic());
        let within = from == to && from > 0 && inside(from - 1) && inside(from);
        let cut = parted(&read, from.min(to), to, near);
        let broken = within || ours[..end].last() == Some(&'-');
        let (cut, hyphen) = match cut {
            Some(cut) => (cut, false),
            None if broken || !words => (near, broken && words),
            None => {
                let low = near.saturating_sub(NEAR).max(floor);
                let high = (near + NEAR).min(read.len());
                (parted(&read, low, high, near).unwrap_or(near), false)
            }
        };
        cuts.push(cut);
        hyphens.push(hyphen);
    }
    cuts.push(read.len());
    hyphens.push(false);
    let texts = members
        .iter()
        .enumerate()
        .map(|(at, &line)| {
            let text: String = read[cuts[at]..cuts[at + 1].max(cuts[at])].iter().collect();
            let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if hyphens[at + 1] && !text.ends_with('-') {
                text.push('-');
            }
            (line, text)
        })
        .collect();
    Laid {
        texts,
        known,
        agreed,
    }
}

fn sought(line: &Printed, piece: &Piece) -> Option<String> {
    let ours: Vec<char> = line.letters.iter().map(|&(c, _)| fold(c)).collect();
    let mut best: Option<(f32, String)> = None;
    for cell in &piece.cells {
        let read: Vec<char> = cell.chars().collect();
        let folded: Vec<char> = read.iter().map(|&c| fold(c)).collect();
        if ours.len() * read.len() > MOST_STEPS {
            continue;
        }
        let pairs = paired(&ours, &folded);
        let same = |i: &usize| pairs[*i].1 == Link::Same;
        let (Some(first), Some(last)) =
            ((0..ours.len()).find(same), (0..ours.len()).rev().find(same))
        else {
            continue;
        };
        let equal = pairs.iter().filter(|(_, link)| *link == Link::Same).count();
        let from = read[..pairs[first].0]
            .iter()
            .rposition(|c| c.is_whitespace())
            .map_or(0, |at| at + 1);
        let to = read[pairs[last].0..]
            .iter()
            .position(|c| c.is_whitespace())
            .map_or(read.len(), |at| pairs[last].0 + at);
        let share = equal as f32 / ours.len().max(to - from) as f32;
        if best.as_ref().is_none_or(|(lead, _)| share > *lead) {
            best = Some((share, read[from..to].iter().collect()));
        }
    }
    best.filter(|(share, _)| *share >= 0.6)
        .map(|(_, text)| text)
}

pub fn matched(lines: &[Printed], reading: &str) -> Vec<Option<String>> {
    let pieces = pieces(reading);
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); pieces.len()];
    for (at, line) in lines.iter().enumerate() {
        let [left, top, right, bottom] = line.place;
        let area = ((right - left) * (bottom - top)).max(1e-3);
        let shared = |piece: &Piece| {
            let [a, b, c, d] = piece.place;
            let wide = (right.min(c + SPARE) - left.max(a - SPARE)).max(0.0);
            let high = (bottom.min(d + SPARE) - top.max(b - SPARE)).max(0.0);
            wide * high / area
        };
        let home = pieces
            .iter()
            .enumerate()
            .map(|(at, piece)| (shared(piece), at))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, home)) = home.filter(|(share, _)| *share >= HELD) {
            members[home].push(at);
        }
    }
    let mut out = vec![None; lines.len()];
    let (mut known, mut agreed) = (0, 0);
    for (piece, members) in pieces.iter().zip(&mut members) {
        if members.is_empty() {
            continue;
        }
        if piece.table {
            for &at in members.iter() {
                out[at] = sought(&lines[at], piece);
            }
            continue;
        }
        ordered(lines, members);
        let found = laid(lines, members, piece);
        if members.iter().any(|&at| lines[at].foreign) {
            known += found.known;
            agreed += found.agreed;
        }
        for (at, text) in found.texts {
            out[at] = Some(text).filter(|text| !text.is_empty());
        }
    }
    if known >= MANY && (agreed as f32) < PROVEN * known as f32 {
        let foreign = out.iter_mut().zip(lines).filter(|(_, line)| line.foreign);
        foreign.for_each(|(text, _)| *text = None);
    }
    out
}
