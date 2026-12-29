use super::{Display, cipher::program::mirrored, spacing::Cell};
use librarian_core::layout::{
    Rect, Word,
    bidi::{self, Kind},
};
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const SHADOW: f32 = 0.1;
const LEVEL: f32 = 0.2;
const FLAT: f32 = 0.1;
const DRIFT: f32 = 0.35;
const SLOPE: f32 = 0.6;
const SWING: f32 = 0.9;
const NEAR: f32 = 1.0;
const SPACE: f32 = 0.15;
const TYPED_SPACE: f32 = 0.4;
const THIN: f32 = 0.05;
const COLUMN: f32 = 2.5;
const PARAGRAPH: f32 = 4.0;
const LOOSE_JOINT: f32 = 0.07;
const FORMS: usize = 8;

type Key = [u32; 4];

pub struct Mark {
    pub text: char,
    /// A sign of comparison as it is drawn.
    pub sign: Option<char>,
    pub index: usize,
    pub word: usize,
}

struct Glyph {
    text: char,
    sign: Option<char>,
    index: usize,
    word: usize,
    size: f32,
    pen: (f32, f32),
    cell: Rect,
    ink: Rect,
    body: Rect,
    key: Option<Key>,
}

struct Shape {
    key: Key,
    pen: (f32, f32),
    ink: Rect,
}

struct Blank {
    pen: (f32, f32),
    wide: Option<f32>,
}

struct Letter {
    text: String,
    lead: usize,
    glyphs: Vec<usize>,
    pen: f32,
    foot: f32,
    cell: Rect,
    ink: Rect,
    kind: Kind,
    split: bool,
}

struct Row {
    letters: Vec<Letter>,
    apart: Vec<bool>,
    foot: f32,
    size: f32,
    span: (f32, f32),
    lean: i64,
}

impl Row {
    fn beside(&self, other: &Self) -> bool {
        let shared = self.span.1.min(other.span.1) - self.span.0.max(other.span.0);
        let narrow = (self.span.1 - self.span.0).min(other.span.1 - other.span.0);
        (self.foot - other.foot).abs() <= PARAGRAPH * self.size && shared >= 0.5 * narrow
    }

    fn ends_leftward(&self) -> bool {
        self.letters.len() > 1
            && !self.apart[0]
            && matches!(
                self.letters[0].text.as_str(),
                "." | "," | "،" | "؛" | ":" | "؟" | "!"
            )
    }

    /// Brackets are stored the way they are read. In a line without letters, a pair
    /// that opens on the right shows the direction.
    fn opens_leftward(&self) -> bool {
        let mut brackets = self.letters.iter().filter_map(|letter| {
            let sign = letter.text.chars().next()?;
            paired(sign).map(|(open, _)| sign == open)
        });
        brackets.next() == Some(false) && brackets.next_back() == Some(true)
    }

    fn stretches(&self) -> Vec<(usize, usize)> {
        let mut found: Vec<(usize, usize)> = Vec::new();
        let (mut start, mut open) = (0, false);
        for at in 0..self.letters.len() {
            if !self.apart[at] {
                continue;
            }
            let token = &self.letters[start..=at];
            let has = |wanted: fn(Kind) -> bool| token.iter().any(|l| wanted(l.kind));
            if has(Kind::right_to_left) {
                match found.last_mut().filter(|_| open) {
                    Some(last) => last.1 = at + 1,
                    None => found.push((start, at + 1)),
                }
                open = true;
            } else if has(|kind| kind == Kind::Left) {
                open = false;
            }
            start = at + 1;
        }
        found
    }
}

struct Page<'a> {
    glyphs: Vec<Glyph>,
    blanks: Vec<Blank>,
    words: &'a [Word],
    reversed: bool,
    joiners: bool,
    arabic: bool,
}

pub fn present(marks: &[Mark]) -> bool {
    let (mut written, mut garbled) = (0usize, 0usize);
    for word in marks.chunk_by(|a, b| a.word == b.word) {
        let letters = || word.iter().map(|m| m.text);
        written += usize::from(letters().any(|c| bidi::kind(c).right_to_left()));
        garbled += usize::from(bidi::garbled(letters()));
    }
    garbled * 4 < written
}

fn key(object: &PdfPageObject<'_>) -> Option<Key> {
    let matrix = object.matrix().ok()?;
    let bounds = object.bounds().ok()?.to_rect();
    Some([
        matrix.e().to_bits(),
        matrix.f().to_bits(),
        bounds.left().value.to_bits(),
        bounds.bottom().value.to_bits(),
    ])
}

fn shapes<'a>(
    objects: impl Iterator<Item = PdfPageObject<'a>>,
    chain: &mut Vec<PdfMatrix>,
    display: &Display,
    found: &mut Vec<Shape>,
) {
    for object in objects {
        if let PdfPageObject::XObjectForm(form) = &object {
            if chain.len() < 8
                && let Ok(matrix) = object.matrix()
            {
                chain.push(matrix);
                shapes(form.iter(), chain, display, found);
                chain.pop();
            }
            continue;
        }
        if !matches!(object, PdfPageObject::Text(_)) {
            continue;
        }
        let (Some(key), Ok(matrix), Ok(bounds)) = (key(&object), object.matrix(), object.bounds())
        else {
            continue;
        };
        let quad = bounds.to_rect();
        let (left, low) = (quad.left().value, quad.bottom().value);
        let (right, high) = (quad.right().value, quad.top().value);
        let corners = [(left, low), (right, low), (right, high), (left, high)];
        let ink = display.rect(corners.map(|(x, y)| super::apply(chain, x, y)));
        let (x, y) = super::apply(chain, matrix.e(), matrix.f());
        found.push(Shape {
            key,
            pen: display.point(x, y),
            ink,
        });
    }
}

fn place(pen: (f32, f32)) -> (i32, i32) {
    ((pen.0 * 20.0) as i32, (pen.1 * 20.0) as i32)
}

fn middle(cell: &Rect) -> f32 {
    cell.x + 0.5 * cell.w
}

fn plain(c: char) -> String {
    if matches!(c, '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}') {
        c.nfkc().collect()
    } else {
        c.to_string()
    }
}

fn closed(c: char) -> bool {
    matches!(
        c,
        '\u{621}'..='\u{625}'
            | '\u{627}'
            | '\u{629}'
            | '\u{62f}'..='\u{632}'
            | '\u{648}'
            | '\u{649}'
            | '\u{671}'..='\u{673}'
            | '\u{675}'..='\u{677}'
            | '\u{688}'..='\u{699}'
            | '\u{6c0}'
            | '\u{6c3}'..='\u{6cb}'
            | '\u{6cd}'
            | '\u{6cf}'
            | '\u{6d2}'..='\u{6d5}'
            | '\u{6ee}'
            | '\u{6ef}'
    )
}

fn readable(letters: impl Iterator<Item = char>) -> bool {
    let letters: Vec<char> = letters.collect();
    let joined = match letters.as_slice() {
        ['ا', rest @ ..] if rest.starts_with(&['ل', 'ل']) => rest,
        all => all,
    };
    let last = joined.len().saturating_sub(1);
    !joined[..last].iter().any(|&c| closed(c))
}

fn same(a: &Rect, b: &Rect) -> bool {
    (a.x - b.x).abs() <= 0.05
}

fn single(glyphs: &[Glyph], a: usize, b: usize) -> bool {
    let (a, b) = (&glyphs[a], &glyphs[b]);
    let arabic = |g: &Glyph| is_combining_mark(g.text) || bidi::kind(g.text) == Kind::Arabic;
    a.key.is_some()
        && a.key == b.key
        && arabic(a)
        && arabic(b)
        && (a.pen.0 - b.pen.0).abs() < 0.01
        && a.index.abs_diff(b.index) <= 4
}

fn grouped(glyphs: &[Glyph], level: &[usize]) -> Vec<Vec<usize>> {
    let mut order = level.to_vec();
    order.sort_by(|&a, &b| {
        glyphs[a]
            .pen
            .0
            .total_cmp(&glyphs[b].pen.0)
            .then(glyphs[a].index.cmp(&glyphs[b].index))
    });
    let mut found: Vec<Vec<usize>> = Vec::new();
    for at in order {
        match found.last_mut() {
            Some(group) if single(glyphs, group[group.len() - 1], at) => group.push(at),
            _ => found.push(vec![at]),
        }
    }
    found
}

fn reversed(glyphs: &[Glyph]) -> bool {
    let order: Vec<usize> = (0..glyphs.len()).collect();
    let mut votes = 0i32;
    for group in grouped(glyphs, &order) {
        let plain = |i: &&usize| !is_combining_mark(glyphs[**i].text);
        let group: Vec<usize> = group.iter().filter(plain).copied().collect();
        if group.len() < 2 || !same(&glyphs[group[0]].ink, &glyphs[group[1]].ink) {
            continue;
        }
        let letters = || group.iter().map(|&i| glyphs[i].text);
        votes += i32::from(readable(letters().rev())) - i32::from(readable(letters()));
        let (first, last) = (group[0], group[group.len() - 1]);
        let article = [first.checked_sub(1), Some(last + 1)]
            .into_iter()
            .flatten()
            .filter_map(|i| glyphs.get(i))
            .any(|glyph| {
                let lead = &glyphs[first];
                glyph.text == 'ا'
                    && (glyph.pen.1 - lead.pen.1).abs() <= LEVEL * lead.size
                    && (0.0..=NEAR * lead.size).contains(&(glyph.pen.0 - lead.cell.right()).abs())
                    && glyph.pen.0 > lead.pen.0
            });
        if article && !letters().any(|c| c == 'ا') {
            votes += i32::from(glyphs[last].text == 'ل') - i32::from(glyphs[first].text == 'ل');
        }
    }
    votes >= 0
}

fn echoed(glyphs: &[Glyph], one: &[usize], two: &[usize]) -> bool {
    let text = |own: &[usize]| own.iter().map(|&i| glyphs[i].text).collect::<Vec<_>>();
    let whole = |own: &[usize]| {
        let bodies = own.iter().map(|&i| glyphs[i].body);
        bodies.reduce(|a, b| a.union(&b)).unwrap_or_default()
    };
    let (a, b) = (whole(one), whole(two));
    one != two && text(one) == text(two) && one.len() > 1 && a.overlap_x(&b) >= 0.5 * a.w.min(b.w)
}

fn attach(glyphs: &mut [Glyph], owner: Option<&Vec<usize>>, part: &Shape, later: bool) {
    for &at in owner.into_iter().flatten() {
        let glyph = &mut glyphs[at];
        let near = NEAR * glyph.size.max(1.0);
        if part.ink.x - glyph.cell.right() > near || glyph.cell.x - part.ink.right() > near {
            continue;
        }
        glyph.body = glyph.body.union(&part.ink);
        glyph.cell = glyph.cell.union(&part.ink);
        if later {
            glyph.pen = part.pen;
        }
        if glyph.cell.x > glyph.pen.0 {
            let right = glyph.cell.right();
            glyph.cell.x = glyph.pen.0;
            glyph.cell.w = right - glyph.pen.0;
        }
    }
}

fn gather(
    marks: &[Mark],
    chars: &PdfPageTextChars<'_>,
    objects: impl Fn(&mut Vec<Shape>),
    display: Display,
) -> (Vec<Glyph>, Vec<Blank>, Vec<usize>) {
    let rect = |r: PdfRect| {
        display.rect([
            (r.left().value, r.bottom().value),
            (r.right().value, r.bottom().value),
            (r.right().value, r.top().value),
            (r.left().value, r.top().value),
        ])
    };
    let mut glyphs: Vec<Glyph> = Vec::with_capacity(marks.len());
    let mut blanks = Vec::new();
    for mark in marks {
        let Ok(character) = chars.get(mark.index) else {
            continue;
        };
        let Ok(pen) = character
            .origin()
            .map(|(x, y)| display.point(x.value, y.value))
        else {
            continue;
        };
        let cell = character.loose_bounds().map(&rect);
        if mark.text.is_whitespace() {
            if cell.is_ok_and(|cell| cell.finite() && cell.w > 0.05) {
                blanks.push(Blank { pen, wide: None });
            }
            continue;
        }
        let Ok(ink) = character.tight_bounds().map(&rect) else {
            continue;
        };
        let size = character.matrix().map_or_else(
            |_| character.scaled_font_size().value.abs(),
            |m| character.unscaled_font_size().value.abs() * m.c().hypot(m.d()),
        );
        let mut cell = cell.unwrap_or(ink);
        if !ink.finite() || !cell.finite() {
            continue;
        }
        if bidi::kind(mark.text).right_to_left() && (0.0..NEAR * size).contains(&(cell.x - pen.0)) {
            cell = Rect::new(pen.0, cell.y, cell.right() - pen.0, cell.h);
        }
        glyphs.push(Glyph {
            text: mark.text,
            sign: mark.sign,
            index: mark.index,
            word: mark.word,
            size,
            pen,
            cell,
            ink,
            body: ink,
            key: character
                .text_object()
                .ok()
                .and_then(|text| key(&PdfPageObject::Text(text))),
        });
    }
    let mut drawn = Vec::new();
    objects(&mut drawn);
    let mut owners: HashMap<Key, Vec<usize>> = HashMap::new();
    for (at, glyph) in glyphs.iter().enumerate() {
        if let Some(key) = glyph.key {
            owners.entry(key).or_default().push(at);
        }
    }
    let mut drawn_blanks = HashSet::new();
    let mut shadows: Vec<usize> = Vec::new();
    let mut owner: Option<&Vec<usize>> = None;
    let mut loose: Vec<&Shape> = Vec::new();
    for (at, shape) in drawn.iter().enumerate() {
        if let Some(own) = owners.get(&shape.key) {
            let whole = own.iter().all(|&i| {
                (glyphs[i].pen.0 - shape.pen.0).abs() < 0.01
                    && bidi::kind(glyphs[i].text).right_to_left()
            });
            let next = whole.then_some(own);
            for part in loose.drain(..) {
                let ahead = next.filter(|_| part.pen.0 >= shape.pen.0 - 0.01);
                attach(&mut glyphs, ahead.or(owner), part, ahead.is_none());
            }
            match (owner, next) {
                (Some(last), Some(own)) if echoed(&glyphs, last, own) => {
                    attach(&mut glyphs, owner, shape, true);
                    shadows.extend(own);
                }
                _ => owner = next,
            }
        } else if !shape.ink.finite() || shape.ink.h <= 0.05 || shape.ink.w <= 0.05 {
            let next = drawn[at + 1..]
                .iter()
                .take(4)
                .take_while(|next| next.ink.h > 0.05)
                .map(|next| next.pen.0 - shape.pen.0)
                .filter(|wide| *wide >= -0.01)
                .reduce(f32::min);
            drawn_blanks.insert(place(shape.pen));
            blanks.push(Blank {
                pen: shape.pen,
                wide: Some(next.unwrap_or(f32::MAX)),
            });
        } else {
            loose.push(shape);
        }
    }
    for part in loose {
        attach(&mut glyphs, owner, part, true);
    }
    blanks.retain(|blank| blank.wide.is_some() || !drawn_blanks.contains(&place(blank.pen)));
    shadows.sort_unstable();
    let removed = shadows.into_iter().rev();
    let echoes = removed.map(|at| glyphs.remove(at).word).collect();
    (glyphs, blanks, echoes)
}

impl Page<'_> {
    fn levels(&self, hidden: bool) -> Vec<(f32, Vec<usize>)> {
        let glyphs = &self.glyphs;
        let mut order: Vec<usize> = (0..glyphs.len())
            .filter(|&i| {
                let word = &self.words[glyphs[i].word];
                !word.rotated && word.hidden == hidden
            })
            .collect();
        order.sort_by(|&a, &b| glyphs[a].pen.1.total_cmp(&glyphs[b].pen.1));
        let mut found: Vec<Vec<usize>> = Vec::new();
        for at in order {
            let glyph = &glyphs[at];
            let near = found.last().is_some_and(|level| {
                let (first, last) = (&glyphs[level[0]], &glyphs[level[level.len() - 1]]);
                let size = glyph.size.min(last.size).max(1.0);
                glyph.pen.1 - last.pen.1 <= LEVEL * size
                    && glyph.pen.1 - first.pen.1 <= DRIFT * size
            });
            match found.last_mut().filter(|_| near) {
                Some(level) => level.push(at),
                None => found.push(vec![at]),
            }
        }
        found.sort_by_key(|level| std::cmp::Reverse(level.len()));
        let mut kept: Vec<(f32, Vec<usize>)> = Vec::new();
        for level in found {
            let swinging = level
                .iter()
                .all(|&i| bidi::kind(glyphs[i].text) == Kind::Arabic);
            let mut rest = Vec::new();
            for at in level.iter().copied() {
                let glyph = &glyphs[at];
                let size = glyph.size.max(1.0);
                let low = kept.partition_point(|level| level.0 < glyph.pen.1 - SWING * size);
                let home = kept
                    .iter()
                    .enumerate()
                    .skip(low)
                    .take_while(|(_, level)| level.0 <= glyph.pen.1 + SWING * size)
                    .filter(|(_, (foot, main))| {
                        let few = level.len() * 2 <= main.len();
                        swinging
                            && (foot - glyph.pen.1).abs() <= if few { SWING } else { SLOPE } * size
                            && main.iter().any(|&other| {
                                let (cell, scale) =
                                    (&glyphs[other].cell, glyphs[other].size / size);
                                (0.6..=1.7).contains(&scale)
                                    && cell.x - glyph.cell.right() < NEAR * size
                                    && glyph.cell.x - cell.right() < NEAR * size
                            })
                    })
                    .min_by(|a, b| {
                        let away = |foot: f32| (foot - glyph.pen.1).abs();
                        away(a.1.0).total_cmp(&away(b.1.0))
                    })
                    .map(|(home, _)| home);
                match home {
                    Some(home) => kept[home].1.push(at),
                    None => rest.push(at),
                }
            }
            if let Some(&middle) = rest.get(rest.len() / 2) {
                let foot = glyphs[middle].pen.1;
                let at = kept.partition_point(|level| level.0 < foot);
                kept.insert(at, (foot, rest));
            }
        }
        kept
    }

    fn overprinted(&self, one: usize, two: usize) -> bool {
        let (a, b) = (&self.glyphs[one], &self.glyphs[two]);
        a.text == b.text
            && (a.pen.0 - b.pen.0).abs() <= SHADOW * a.size
            && (a.size - b.size).abs() <= 0.05 * a.size
            && a.ink.overlap_x(&b.ink) >= 0.6 * a.ink.w.min(b.ink.w)
    }

    fn order(&self, group: &mut Vec<usize>) {
        let glyphs = &self.glyphs;
        let (mut marks, mut letters): (Vec<usize>, Vec<usize>) = group
            .iter()
            .partition(|&&i| is_combining_mark(glyphs[i].text));
        let split = letters
            .windows(2)
            .any(|pair| !same(&glyphs[pair[0]].ink, &glyphs[pair[1]].ink));
        let forward = readable(letters.iter().map(|&i| glyphs[i].text));
        let backward = readable(letters.iter().rev().map(|&i| glyphs[i].text));
        let holy =
            |text: Vec<char>| matches!(text.as_slice(), ['ا', 'ل', 'ل', 'ه'] | ['ل', 'ل', 'ه']);
        let spelled = || letters.iter().map(|&i| glyphs[i].text);
        let leading = if holy(spelled().rev().collect()) {
            true
        } else if holy(spelled().collect()) {
            false
        } else if split {
            let ends = (letters[0], letters[letters.len() - 1]);
            glyphs[ends.0].ink.x < glyphs[ends.1].ink.x
        } else {
            self.reversed
        };
        if backward && (leading || !forward) {
            letters.reverse();
        }
        marks.sort_by_key(|&i| glyphs[i].text != '\u{651}');
        letters.extend(marks);
        *group = letters;
    }

    fn letters(&self, foot: f32, level: &[usize]) -> Vec<Letter> {
        let glyphs = &self.glyphs;
        let (strokes, solid): (Vec<usize>, Vec<usize>) =
            level.iter().partition(|&&i| self.stroke(i));
        let mut found: Vec<Letter> = Vec::new();
        let mut marks: Vec<usize> = Vec::new();
        let mut above: Option<usize> = None;
        for mut group in grouped(glyphs, &solid) {
            if let (Some(last), [only]) = (above, group.as_slice())
                && self.overprinted(last, *only)
                && let Some(letter) = found.last_mut()
            {
                letter.glyphs.push(*only);
                continue;
            }
            above = None;
            let letter = |i: &&usize| !is_combining_mark(glyphs[**i].text);
            let Some(&lead) = group.iter().find(letter) else {
                marks.extend(group);
                continue;
            };
            if group.len() > 1 {
                self.order(&mut group);
            } else {
                above = Some(lead);
            }
            let union = |of: fn(&Glyph) -> Rect| {
                group
                    .iter()
                    .map(|&i| of(&glyphs[i]))
                    .reduce(|a, b| a.union(&b))
                    .unwrap_or_default()
            };
            found.push(Letter {
                text: group.iter().map(|&i| plain(glyphs[i].text)).collect(),
                lead,
                pen: glyphs[lead].pen.0,
                foot,
                cell: union(|g| g.cell),
                ink: union(|g| g.body),
                kind: bidi::kind(glyphs[lead].text),
                split: false,
                glyphs: group,
            });
        }
        found.sort_by(|a, b| a.pen.total_cmp(&b.pen).then(a.lead.cmp(&b.lead)));
        let bases = found.len();
        let mut worn: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in marks {
            let kind = bidi::kind(glyphs[i].text);
            let at = middle(&glyphs[i].ink);
            let home = found[..bases].partition_point(|letter| letter.pen <= at);
            let bears = |letter: &Letter| letter.kind.right_to_left() || !kind.right_to_left();
            let away = |ink: &Rect| (ink.x - at).max(at - ink.right()).max(0.0);
            let near = home
                .checked_sub(1)
                .filter(|&home| bears(&found[home]) && found[home].cell.right() >= at)
                .or_else(|| {
                    (0..bases)
                        .filter(|&letter| bears(&found[letter]))
                        .min_by(|&a, &b| away(&found[a].ink).total_cmp(&away(&found[b].ink)))
                });
            match near {
                Some(base) => worn.entry(base).or_default().push(i),
                None => found.push(Letter {
                    text: glyphs[i].text.to_string(),
                    lead: i,
                    glyphs: vec![i],
                    pen: glyphs[i].pen.0,
                    foot,
                    cell: glyphs[i].cell,
                    ink: glyphs[i].body,
                    kind,
                    split: false,
                }),
            }
        }
        for (base, mut marks) in worn {
            marks.sort_by_key(|&i| glyphs[i].text != '\u{651}');
            for i in marks {
                if !found[base].text.contains(glyphs[i].text) {
                    found[base].text.push(glyphs[i].text);
                }
                found[base].glyphs.push(i);
            }
        }
        found.extend(strokes.into_iter().map(|i| Letter {
            text: String::new(),
            lead: i,
            glyphs: vec![i],
            pen: glyphs[i].pen.0,
            foot,
            cell: glyphs[i].cell,
            ink: glyphs[i].ink,
            kind: Kind::Arabic,
            split: false,
        }));
        found.sort_by(|a, b| a.pen.total_cmp(&b.pen).then(a.lead.cmp(&b.lead)));
        found
    }

    fn apart(&self, foot: f32, line: &mut [Letter]) -> (Vec<bool>, Vec<usize>) {
        let size = |letter: &Letter| self.glyphs[letter.lead].size.max(1.0);
        let Some(first) = line.first() else {
            return (Vec::new(), vec![0]);
        };
        let mut spaces: Vec<(f32, Option<f32>)> = self
            .blanks
            .iter()
            .filter(|blank| (blank.pen.1 - foot).abs() <= FLAT * size(first))
            .map(|blank| (blank.pen.0, blank.wide))
            .collect();
        spaces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reach = f32::MIN;
        let mut gaps = Vec::with_capacity(line.len());
        for at in 1..line.len() {
            let (left, right) = (&line[at - 1], &line[at]);
            reach = reach.max(left.cell.right());
            let gap = (right.cell.x - reach) / size(left);
            let next = spaces.partition_point(|space| space.0 <= left.pen + 0.01);
            let last = spaces.partition_point(|space| space.0 <= right.pen + 0.01);
            let typed = spaces[next..last.max(next)].iter().any(|(x, wide)| {
                let rest = right.pen - x;
                x - left.pen > THIN * size(left)
                    && wide.map_or(rest, |wide| wide.min(rest)) > THIN * size(left)
            });
            gaps.push((gap, typed));
            line[at].split = next < last && !typed;
            if gap > COLUMN {
                reach = f32::MIN;
            }
        }
        let mut typed: Vec<f32> = gaps.iter().filter(|gap| gap.1).map(|gap| gap.0).collect();
        let wide = gaps.iter().filter(|gap| gap.0 > SPACE).count();
        typed.sort_by(f32::total_cmp);
        let limit = match typed.get(typed.len() / 2) {
            Some(usual) if typed.len() * 2 >= wide => {
                if *usual < SPACE {
                    TYPED_SPACE
                } else {
                    (0.7 * usual).clamp(SPACE, TYPED_SPACE)
                }
            }
            _ => SPACE,
        };
        let mut apart: Vec<bool> = gaps.iter().map(|&(gap, t)| t || gap > limit).collect();
        apart.push(true);
        let mut columns = vec![0];
        let breaks = gaps.iter().enumerate().filter(|(_, gap)| gap.0 > COLUMN);
        columns.extend(breaks.map(|(at, _)| at + 1));
        columns.push(line.len());
        (apart, columns)
    }

    fn lean(&self, line: &[Letter], apart: &[bool]) -> i64 {
        let mut sum = 0;
        let (mut right, mut left, mut plain) = (false, false, true);
        for (at, letter) in line.iter().enumerate() {
            right |= letter.kind.right_to_left();
            left |= letter.kind == Kind::Left;
            plain &= letter.kind != Kind::Digit && letter.text != "/";
            if apart[at] {
                sum += i64::from(right) - i64::from(left && plain && !right);
                (right, left, plain) = (false, false, true);
            }
        }
        sum
    }

    fn read(&self, line: &[Letter], apart: &[bool], leftward: bool) -> Vec<Vec<(String, usize)>> {
        let kinds: Vec<Kind> = line.iter().map(|l| l.kind).collect();
        let steps = bidi::logical(&kinds, |i| apart[i], leftward);
        let breaks = bidi::breaks(&steps, |i| apart[i]);
        let mut words: Vec<Vec<(String, usize, bool)>> = vec![Vec::new()];
        for (step, open) in steps.iter().zip(breaks) {
            if open {
                words.push(Vec::new());
            }
            if let Some(word) = words.last_mut() {
                if let Some((text, last, true)) = word.last_mut()
                    && self.unjoined(&line[*last], &line[step.at])
                {
                    text.push('\u{200c}');
                }
                let text = match self.glyphs[line[step.at].lead].sign {
                    Some(sign) if step.turned => mirrored(sign).unwrap_or(sign).to_string(),
                    Some(sign) => sign.to_string(),
                    None => line[step.at].text.clone(),
                };
                word.push((text, step.at, step.turned));
            }
        }
        turned(&mut words, leftward);
        words
            .into_iter()
            .map(|word| word.into_iter().map(|(text, at, _)| (text, at)).collect())
            .collect()
    }

    fn stroke(&self, at: usize) -> bool {
        let glyph = &self.glyphs[at];
        self.arabic
            && (glyph.text.is_alphanumeric()
                || glyph.text.is_ascii_graphic() && !"-_=~.,'\"`^".contains(glyph.text))
            && !bidi::kind(glyph.text).right_to_left()
            && glyph.ink.h <= 0.15 * glyph.size
            && glyph.ink.w >= 1.5 * glyph.ink.h
    }

    fn remnant(&self, home: usize, glyphs: &[usize]) -> (Word, Cell) {
        let first = &self.glyphs[glyphs[0]];
        let of = |rect: fn(&Glyph) -> Rect| {
            let rects = glyphs.iter().map(|&i| rect(&self.glyphs[i]));
            rects.reduce(|a, b| a.union(&b)).unwrap_or_default()
        };
        let word = Word {
            text: glyphs.iter().map(|&i| self.glyphs[i].text).collect(),
            bbox: of(|g| g.ink),
            size: first.size,
            baseline: first.pen.1,
            hyphen: false,
            superscript_start: None,
            scripts: Vec::new(),
            ..self.words[home].clone()
        };
        let cell = Cell {
            bounds: of(|g| g.cell),
            first: first.index,
        };
        (word, cell)
    }

    fn unjoined(&self, before: &Letter, after: &Letter) -> bool {
        let end = before
            .text
            .chars()
            .rfind(|c| !is_combining_mark(*c) && *c != '\u{640}');
        let closing = |c: char| closed(c) && c != '\u{649}';
        before.kind == Kind::Arabic
            && !after.text.is_empty()
            && after.kind == Kind::Arabic
            && !after.text.starts_with('\u{621}')
            && end.is_some_and(|c| !closing(c))
            && before.ink.x - after.ink.right()
                > if before.split {
                    0.0
                } else if self.joiners {
                    LOOSE_JOINT * self.glyphs[before.lead].size
                } else {
                    f32::MAX
                }
    }

    fn word(&self, line: &[Letter], pieces: &[(String, usize)], home: usize) -> (Word, Cell) {
        let solid = |at: usize| line[at].text.contains(char::is_alphanumeric);
        let ids = || pieces.iter().map(|piece| piece.1);
        let lead = ids().find(|&at| solid(at)).unwrap_or(pieces[0].1);
        let first = &self.glyphs[line[lead].lead];
        let size = first.size.max(1.0);
        let (mut bounds, mut ink) = (line[lead].cell, line[lead].ink);
        for at in ids().filter(|&at| solid(at)) {
            bounds = bounds.union(&line[at].cell);
            ink = ink.union(&line[at].ink);
        }
        for at in ids() {
            let cell = &line[at].cell;
            if cell.x - bounds.right() < size && bounds.x - cell.right() < size {
                bounds = bounds.union(cell);
                ink = ink.union(&line[at].ink);
            }
        }
        let word = Word {
            text: pieces.iter().map(|piece| piece.0.as_str()).collect(),
            bbox: ink,
            size: first.size,
            baseline: line[lead].foot,
            line: self.words[home].line,
            hyphen: false,
            superscript_start: None,
            scripts: Vec::new(),
            ..self.words[first.word].clone()
        };
        let glyphs = ids().flat_map(|at| &line[at].glyphs);
        let first = glyphs.map(|&i| self.glyphs[i].index).min();
        let cell = Cell {
            bounds,
            first: first.unwrap_or_default(),
        };
        (word, cell)
    }
}

fn paired(c: char) -> Option<(char, char)> {
    [('(', ')'), ('[', ']'), ('{', '}'), ('«', '»'), ('‹', '›')]
        .into_iter()
        .find(|&(open, close)| c == open || c == close)
}

fn balanced(opens: impl Iterator<Item = bool>) -> bool {
    let mut depth = 0;
    for open in opens {
        depth += if open { 1 } else { -1 };
        if depth < 0 {
            return false;
        }
    }
    depth == 0
}

/// A bracket of a line: the word and the piece that hold it, the two signs of its
/// kind, whether the file has the opening one, and whether it opens.
struct Bracket {
    at: (usize, usize),
    pair: (char, char),
    stored: bool,
    opens: bool,
}

/// A file stores the brackets of a line in one way. Where the blanks beside them give
/// both signs of a kind the same role, the way that closes every pair decides.
fn settle(brackets: &mut [Bracket]) {
    for kind in ['(', '[', '{', '«', '‹'] {
        let own = || brackets.iter().filter(|b| b.pair.0 == kind);
        let role =
            |stored: bool, opens: bool| own().any(|b| b.stored == stored && b.opens == opens);
        let torn = [true, false]
            .iter()
            .any(|&o| role(true, o) && role(false, o));
        let ways = [true, false].map(|way| balanced(own().map(|b| b.stored == way)));
        if torn && ways[0] != ways[1] {
            for bracket in brackets.iter_mut().filter(|b| b.pair.0 == kind) {
                bracket.opens = bracket.stored == ways[0];
            }
        }
    }
}

fn turned(words: &mut [Vec<(String, usize, bool)>], leftward: bool) {
    let bracket = |piece: &(String, usize, bool)| {
        let mut chars = piece.0.chars();
        chars
            .next()
            .filter(|_| chars.next().is_none())
            .and_then(paired)
    };
    let mut open: Vec<char> = Vec::new();
    let mut brackets: Vec<Bracket> = Vec::new();
    for (index, word) in words.iter_mut().enumerate() {
        let solid = |piece: &(String, usize, bool)| piece.0.contains(char::is_alphanumeric);
        let first = word.iter().position(solid);
        let last = word.iter().rposition(solid);
        if leftward && let (Some(first), Some(last)) = (first, last) {
            for (at, piece) in word.iter_mut().enumerate().filter(|(_, piece)| !piece.2) {
                let double = matches!(piece.0.as_str(), "“" | "”");
                if double && (at < first || at > last) {
                    piece.0 = if at < first { "“" } else { "”" }.to_owned();
                }
            }
        }
        let drawn: Vec<bool> = word
            .iter()
            .filter_map(|piece| bracket(piece).map(|pair| piece.0.starts_with(pair.0)))
            .collect();
        let pairs = [true, false].map(|as_drawn| balanced(drawn.iter().map(|&o| o == as_drawn)));
        let mut deep: Vec<char> = Vec::new();
        let mut met = 0;
        for at in 0..word.len() {
            let Some((left, right)) = bracket(&word[at]) else {
                continue;
            };
            let shown = drawn[met];
            met += 1;
            let within = deep.iter().filter(|&&o| o == left).count();
            let ahead = word[at + 1..]
                .iter()
                .filter(|piece| bracket(piece).is_some_and(|pair| pair.0 == left))
                .count();
            let opens = match (first, last) {
                _ if pairs[0] != pairs[1] => shown == pairs[0],
                (Some(first), _) if at < first => true,
                (_, Some(last)) if at > last => false,
                (Some(_), _) if within + ahead > 0 => within < ahead,
                _ => !open.contains(&left),
            };
            if opens {
                open.push(left);
                deep.push(left);
            } else {
                for stack in [&mut open, &mut deep] {
                    if let Some(at) = stack.iter().rposition(|&o| o == left) {
                        stack.remove(at);
                    }
                }
            }
            if word[at].2 || leftward {
                brackets.push(Bracket {
                    at: (index, at),
                    pair: (left, right),
                    stored: shown,
                    opens,
                });
            }
        }
    }
    settle(&mut brackets);
    for bracket in brackets {
        let (left, right) = bracket.pair;
        let sign = if bracket.opens { left } else { right };
        words[bracket.at.0][bracket.at.1].0 = sign.to_string();
    }
}

#[test]
fn a_bracket_behind_a_misplaced_blank_opens() {
    let read = |line: &str| {
        let word = |word: &str| word.chars().map(|c| (c.to_string(), 0, true)).collect();
        let mut words: Vec<Vec<_>> = line.split(' ').map(word).collect();
        turned(&mut words, true);
        let words = words
            .iter()
            .map(|word| word.iter().map(|p| p.0.as_str()).collect());
        words.collect::<Vec<String>>().join(" ")
    };
    for stored in ["است( مانند گرمايي) در", "است) مانند گرمايي( در"]
    {
        assert_eq!(read(stored), "است( مانند گرمايي) در");
    }
    assert_eq!(read("گرمايي( در )مانند"), "گرمايي) در (مانند");
}

pub fn rebuild(
    page: &PdfPage<'_>,
    display: Display,
    chars: &PdfPageTextChars<'_>,
    marks: &[Mark],
    words: &mut Vec<Word>,
    cells: &mut Vec<Cell>,
) {
    let walk = |found: &mut Vec<Shape>| {
        shapes(page.objects().iter(), &mut Vec::new(), &display, found);
    };
    let (mut glyphs, blanks, echoes) = gather(marks, chars, walk, display);
    let mut known = vec![0usize; words.len()];
    for word in glyphs.iter().map(|g| g.word).chain(echoes.iter().copied()) {
        known[word] += 1;
    }
    glyphs.retain(|g| known[g.word] == words[g.word].text.chars().count());
    let script = |g: &Glyph| bidi::kind(g.text) == Kind::Arabic;
    let eastern = |g: &&Glyph| matches!(g.text, 'ک' | 'ی' | 'گ' | 'پ' | 'چ' | 'ہ' | 'ے');
    let page = Page {
        reversed: reversed(&glyphs),
        arabic: glyphs.iter().any(script),
        joiners: glyphs.iter().filter(eastern).count() >= FORMS,
        glyphs,
        blanks,
        words,
    };
    let mut gone = vec![false; words.len()];
    for word in echoes {
        gone[word] = true;
    }
    let mut read = vec![false; page.glyphs.len()];
    let mut made: BTreeMap<usize, Vec<(Word, Cell)>> = BTreeMap::new();
    let mut rows: Vec<Row> = Vec::new();
    for (foot, level) in [false, true]
        .into_iter()
        .flat_map(|hidden| page.levels(hidden))
    {
        let mut line = page.letters(foot, &level);
        let (apart, columns) = page.apart(foot, &mut line);
        for pair in columns.windows(2).rev() {
            let letters = line.split_off(pair[0]);
            if let Some(first) = letters.first() {
                let apart = apart[pair[0]..pair[1]].to_vec();
                rows.push(Row {
                    lean: page.lean(&letters, &apart),
                    size: page.glyphs[first.lead].size.max(1.0),
                    span: (first.cell.x, letters[letters.len() - 1].cell.right()),
                    foot,
                    letters,
                    apart,
                });
            }
        }
    }
    let whole: i64 = rows.iter().map(|row| row.lean).sum();
    for row in &rows {
        let near = rows.iter().filter(|other| row.beside(other));
        let near: i64 = near.map(|other| other.lean).sum();
        let plain = !row.letters.iter().any(|l| l.kind.right_to_left());
        let shown = || row.ends_leftward() || row.opens_leftward();
        if plain && !(near > 0 && whole > 0 && shown()) {
            continue;
        }
        let leftward = near + 3 * whole.signum() > 0;
        let parts = if leftward {
            vec![(0, row.letters.len())]
        } else {
            row.stretches()
        };
        for (from, to) in parts {
            let (letters, apart) = (&row.letters[from..to], &row.apart[from..to]);
            let old = letters.iter().flat_map(|l| &l.glyphs);
            let old: Vec<usize> = old.map(|&i| page.glyphs[i].word).collect();
            let Some(&home) = old.iter().min() else {
                continue;
            };
            for &word in &old {
                gone[word] = true;
            }
            for &i in letters.iter().flat_map(|l| &l.glyphs) {
                read[i] = true;
            }
            for pieces in page.read(letters, apart, leftward) {
                if pieces.iter().any(|piece| !piece.0.is_empty()) {
                    let mut word = page.word(letters, &pieces, home);
                    word.0.leftward = leftward;
                    made.entry(home).or_default().push(word);
                }
            }
        }
    }
    if made.is_empty() {
        return;
    }
    let mut rest: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (i, glyph) in page.glyphs.iter().enumerate() {
        if gone[glyph.word] && !read[i] && !page.stroke(i) {
            let key = (glyph.word, glyph.pen.1.to_bits());
            rest.entry(key).or_default().push(i);
        }
    }
    for ((home, _), glyphs) in rest {
        let word = page.remnant(home, &glyphs);
        made.entry(home).or_default().push(word);
    }
    let kept = std::mem::take(words).into_iter().zip(std::mem::take(cells));
    for (at, (word, cell)) in kept.enumerate() {
        for (word, cell) in made.remove(&at).into_iter().flatten() {
            words.push(word);
            cells.push(cell);
        }
        if !gone[at] {
            words.push(word);
            cells.push(cell);
        }
    }
}
