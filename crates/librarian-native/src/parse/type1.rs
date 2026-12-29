//! Fonts in the first PostScript format. A file holds them in a program whose
//! second part is encrypted with a published key.
use super::cipher::program::spelled;
use std::collections::HashMap;
use ttf_parser::OutlineBuilder;

const PROGRAM: u16 = 55665;
const GLYPH: u16 = 4330;
/// Bytes of an encrypted part that mean nothing.
const BLIND: usize = 4;
/// The code of the blank.
const BLANK: f32 = 32.0;
const DEEPEST: usize = 10;
const MOST: usize = 65_536;

/// The accents of the standard encoding, for letters that are built of two glyphs.
const ACCENTS: [(u8, &str); 14] = [
    (193, "grave"),
    (194, "acute"),
    (195, "circumflex"),
    (196, "tilde"),
    (197, "macron"),
    (198, "breve"),
    (199, "dotaccent"),
    (200, "dieresis"),
    (202, "ring"),
    (203, "cedilla"),
    (205, "hungarumlaut"),
    (206, "ogonek"),
    (207, "caron"),
    (245, "dotlessi"),
];

pub struct Type1 {
    /// Names and programs of the glyphs, in the order of the file.
    glyphs: Vec<(String, Vec<u8>)>,
    parts: HashMap<usize, Vec<u8>>,
    /// The size of its letters in its own units.
    pub em: f32,
}

fn decrypted(data: &[u8], mut key: u16, skip: usize) -> Vec<u8> {
    let plain = data.iter().map(|byte| {
        let clear = byte ^ (key >> 8) as u8;
        key = (u16::from(*byte).wrapping_add(key))
            .wrapping_mul(52845)
            .wrapping_add(22719);
        clear
    });
    plain.skip(skip).collect()
}

fn find(data: &[u8], what: &[u8]) -> Option<usize> {
    data.windows(what.len()).position(|part| part == what)
}

/// The segments of a font file for personal computers, put together.
fn whole(data: &[u8]) -> Vec<u8> {
    let (mut all, mut at) = (Vec::with_capacity(data.len()), 0);
    while let Some([0x80, 1 | 2, a, b, c, d]) = data.get(at..at + 6) {
        let length = u32::from_le_bytes([*a, *b, *c, *d]) as usize;
        let end = (at + 6).saturating_add(length).min(data.len());
        all.extend(&data[at + 6..end]);
        at = end;
    }
    if all.is_empty() { data.to_vec() } else { all }
}

/// Reads the words of the program one after the other.
struct Words<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Words<'a> {
    fn word(&mut self) -> Option<&'a [u8]> {
        let space = |b: &u8| b.is_ascii_whitespace() || *b == 0;
        let ends = |b: &u8| space(b) || matches!(b, b'/' | b'[' | b']' | b'{' | b'}');
        self.at += self.data.get(self.at..)?.iter().position(|b| !space(b))?;
        let rest = &self.data[self.at + 1..];
        let length = 1 + rest.iter().position(ends).unwrap_or(rest.len());
        self.at += length;
        Some(&self.data[self.at - length..self.at])
    }

    fn number(&mut self) -> Option<usize> {
        std::str::from_utf8(self.word()?).ok()?.parse().ok()
    }

    /// The bytes that follow their count, one word and one blank.
    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        self.word()?;
        let from = self.at + 1;
        let bytes = self.data.get(from..from.checked_add(count)?)?;
        self.at = from + count;
        Some(bytes)
    }
}

impl Type1 {
    pub fn parse(data: &[u8]) -> Option<Self> {
        let data = whole(data);
        if !data.starts_with(b"%!") {
            return None;
        }
        let at = find(&data, b"eexec")? + 5;
        let (open, sealed) = data.split_at(at);
        let sealed = &sealed[sealed
            .iter()
            .take_while(|b| b.is_ascii_whitespace())
            .count()..];
        let hex = sealed.len() > 4 && sealed[..4].iter().all(u8::is_ascii_hexdigit);
        let digits = sealed.iter().filter_map(|b| char::from(*b).to_digit(16));
        let digits: Vec<u8> = digits.filter(|_| hex).map(|digit| digit as u8).collect();
        let bytes: Vec<u8> = digits.chunks_exact(2).map(|p| p[0] << 4 | p[1]).collect();
        let private = decrypted(if hex { &bytes } else { sealed }, PROGRAM, BLIND);
        let scale = find(open, b"/FontMatrix").and_then(|at| {
            let mut words = Words { data: open, at };
            words.nth_after(b"[")
        });
        let blind = match find(&private, b"/lenIV") {
            Some(at) => {
                let mut words = Words {
                    data: &private,
                    at: at + 6,
                };
                // A negative count says that nothing is encrypted.
                words.number()
            }
            None => Some(BLIND),
        };
        let open = |code: &[u8]| match blind {
            Some(blind) => decrypted(code, GLYPH, blind),
            None => code.to_vec(),
        };
        let start = find(&private, b"/CharStrings")?;
        let mut parts = HashMap::new();
        if let Some(at) = find(&private[..start], b"/Subrs") {
            let mut words = Words {
                data: &private[..start],
                at: at + 6,
            };
            while let Some(word) = words.word() {
                if word != b"dup" {
                    // Between two parts stands the word that stores the first.
                    if word.starts_with(b"/") {
                        break;
                    }
                    continue;
                }
                let (Some(number), Some(count)) = (words.number(), words.number()) else {
                    break;
                };
                parts.insert(number, open(words.bytes(count)?));
            }
        }
        let mut words = Words {
            data: &private,
            at: start + 12,
        };
        let mut glyphs = Vec::new();
        while let Some(word) = words.word() {
            if word == b"end" && !glyphs.is_empty() {
                break;
            }
            let Some(name) = word.strip_prefix(b"/") else {
                continue;
            };
            let Some(code) = words.number().and_then(|count| words.bytes(count)) else {
                break;
            };
            glyphs.push((String::from_utf8_lossy(name).into_owned(), open(code)));
            if glyphs.len() == MOST {
                break;
            }
        }
        (!glyphs.is_empty()).then_some(Self {
            glyphs,
            parts,
            em: (1.0 / scale.unwrap_or(0.001).abs().max(1e-6)).round(),
        })
    }

    pub fn len(&self) -> usize {
        self.glyphs.len()
    }

    pub fn name(&self, place: usize) -> Option<&str> {
        Some(&self.glyphs.get(place)?.0)
    }

    /// Whether the outline of a glyph was drawn to its end.
    /// The distance to the next glyph, when the outline was drawn to its end.
    pub fn outline(&self, place: usize, builder: &mut dyn OutlineBuilder) -> Option<f32> {
        let mut pen = Pen::new(self, builder);
        pen.run(&self.glyphs.get(place)?.1, 0)?;
        Some(pen.advance.unwrap_or_default())
    }
}

impl Words<'_> {
    /// The number behind a word that opens a list.
    fn nth_after(&mut self, open: &[u8]) -> Option<f32> {
        while let Some(word) = self.word() {
            if let Some(rest) = word.strip_prefix(open) {
                let word = if rest.is_empty() { self.word()? } else { rest };
                return std::str::from_utf8(word).ok()?.parse().ok();
            }
        }
        None
    }
}

struct Pen<'a, 'b> {
    font: &'a Type1,
    builder: &'b mut dyn OutlineBuilder,
    at: (f32, f32),
    /// Where the glyph begins on its line.
    side: f32,
    advance: Option<f32>,
    stack: Vec<f32>,
    /// What the interpreter of the page gives back to a glyph.
    given: Vec<f32>,
    /// The points of a flat curve that is drawn as a line at small sizes.
    flex: Option<Vec<(f32, f32)>>,
    open: bool,
}

impl<'a, 'b> Pen<'a, 'b> {
    fn new(font: &'a Type1, builder: &'b mut dyn OutlineBuilder) -> Self {
        Self {
            font,
            builder,
            at: (0.0, 0.0),
            side: 0.0,
            advance: None,
            stack: Vec::new(),
            given: Vec::new(),
            flex: None,
            open: false,
        }
    }

    fn go(&mut self, x: f32, y: f32) {
        self.at = (self.at.0 + x, self.at.1 + y);
        match &mut self.flex {
            Some(points) => points.push(self.at),
            None => {
                self.close();
                self.builder.move_to(self.at.0, self.at.1);
                self.open = true;
            }
        }
    }

    fn close(&mut self) {
        if std::mem::take(&mut self.open) {
            self.builder.close();
        }
    }

    fn line(&mut self, x: f32, y: f32) {
        self.at = (self.at.0 + x, self.at.1 + y);
        self.builder.line_to(self.at.0, self.at.1);
    }

    fn curve(&mut self, steps: [f32; 6]) {
        let [a, b, c, d, e, f] = steps;
        let one = (self.at.0 + a, self.at.1 + b);
        let two = (one.0 + c, one.1 + d);
        self.at = (two.0 + e, two.1 + f);
        let (x, y) = self.at;
        self.builder.curve_to(one.0, one.1, two.0, two.1, x, y);
    }

    /// The arguments of an operator, which empties the stack.
    fn taken<const N: usize>(&mut self) -> Option<[f32; N]> {
        let from = self.stack.len().checked_sub(N)?;
        let taken = self.stack[from..].try_into().ok();
        self.stack.clear();
        taken
    }

    /// Run the program of a glyph. `Some(true)` is its end.
    fn run(&mut self, code: &[u8], depth: usize) -> Option<bool> {
        if depth > DEEPEST {
            return None;
        }
        let mut at = 0;
        while let Some(&byte) = code.get(at) {
            let next = |i: usize| code.get(at + i).copied().map(f32::from);
            let value = match byte {
                32..=246 => Some((f32::from(byte) - 139.0, 1)),
                247..=250 => Some(((f32::from(byte) - 247.0) * 256.0 + next(1)? + 108.0, 2)),
                251..=254 => Some((-(f32::from(byte) - 251.0) * 256.0 - next(1)? - 108.0, 2)),
                255 => {
                    let bytes = code.get(at + 1..at + 5)?.try_into().ok()?;
                    Some((i32::from_be_bytes(bytes) as f32, 5))
                }
                _ => None,
            };
            if let Some((value, length)) = value {
                self.stack.push(value);
                at += length;
                continue;
            }
            let second = if byte == 12 { *code.get(at + 1)? } else { 0 };
            at += if byte == 12 { 2 } else { 1 };
            match (byte, second) {
                (1 | 3, _) | (12, 0..=2) => self.stack.clear(),
                (4, _) => {
                    let [y] = self.taken()?;
                    self.go(0.0, y);
                }
                (5, _) => {
                    let [x, y] = self.taken()?;
                    self.line(x, y);
                }
                (6, _) => {
                    let [x] = self.taken()?;
                    self.line(x, 0.0);
                }
                (7, _) => {
                    let [y] = self.taken()?;
                    self.line(0.0, y);
                }
                (8, _) => {
                    let steps = self.taken()?;
                    self.curve(steps);
                }
                (9, _) => {
                    self.close();
                    self.stack.clear();
                }
                (10, _) => {
                    let part = self.stack.pop()? as usize;
                    let part = self.font.parts.get(&part)?;
                    if self.run(part, depth + 1)? {
                        return Some(true);
                    }
                }
                (11, _) => return Some(false),
                (13, _) => {
                    let [side, advance] = self.taken()?;
                    self.begin(side, 0.0, advance);
                }
                (14, _) => {
                    self.close();
                    return Some(true);
                }
                (21, _) => {
                    let [x, y] = self.taken()?;
                    self.go(x, y);
                }
                (22, _) => {
                    let [x] = self.taken()?;
                    self.go(x, 0.0);
                }
                (30, _) => {
                    let [a, b, c, d] = self.taken()?;
                    self.curve([0.0, a, b, c, d, 0.0]);
                }
                (31, _) => {
                    let [a, b, c, d] = self.taken()?;
                    self.curve([a, 0.0, b, c, 0.0, d]);
                }
                (12, 6) => {
                    let parts = self.taken()?;
                    return self.join(parts, depth);
                }
                (12, 7) => {
                    let [side, base, advance, _] = self.taken()?;
                    self.begin(side, base, advance);
                }
                (12, 12) => {
                    let (below, above) = (self.stack.pop()?, self.stack.pop()?);
                    self.stack.push(above / below);
                }
                (12, 16) => self.ask()?,
                (12, 17) => self.stack.push(self.given.pop()?),
                // The point is known.
                (12, 33) => self.stack.clear(),
                _ => return None,
            }
        }
        Some(false)
    }

    fn begin(&mut self, side: f32, base: f32, advance: f32) {
        // A part of a joined letter keeps the place that was given to it.
        self.at = (self.at.0 + side, self.at.1 + base);
        self.side = side;
        self.advance.get_or_insert(advance);
    }

    /// A letter and its accent. Both are named by the standard encoding.
    fn join(&mut self, [side, x, y, base, accent]: [f32; 5], depth: usize) -> Option<bool> {
        let part = |code: f32| {
            if code == BLANK {
                return Some([].as_slice());
            }
            let accent = ACCENTS.iter().find(|(own, _)| f32::from(*own) == code);
            let sign = char::from(code as u8).to_string();
            let mut glyphs = self.font.glyphs.iter();
            let glyph = glyphs.find(|(name, _)| match accent {
                Some((_, accent)) => name == accent,
                None => spelled(name).as_ref() == Some(&sign),
            });
            glyph.map(|(_, code)| code.as_slice())
        };
        let (base, accent) = (part(base)?, part(accent)?);
        let start = self.side;
        self.at = (0.0, 0.0);
        self.run(base, depth + 1)?;
        self.at = (start - side + x, y);
        self.run(accent, depth + 1)
    }

    /// A call of a procedure of the interpreter: flat curves and the choice of hints.
    fn ask(&mut self) -> Option<()> {
        let (which, count) = (self.stack.pop()?, self.stack.pop()?);
        let from = self.stack.len().checked_sub(count as usize)?;
        let values = self.stack.split_off(from);
        self.given.clear();
        match which as u32 {
            0 => {
                let points = self.flex.take()?;
                let [_, a, b, c, d, e, f] = points.try_into().ok()?;
                for [one, two, end] in [[a, b, c], [d, e, f]] {
                    self.builder
                        .curve_to(one.0, one.1, two.0, two.1, end.0, end.1);
                }
                self.at = f;
                self.given = vec![f.1, f.0];
            }
            1 => self.flex = Some(Vec::with_capacity(7)),
            2 => {}
            _ => self.given = values.into_iter().rev().collect(),
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encrypted(plain: &[u8], mut key: u16) -> Vec<u8> {
        let seal = |byte: &u8| {
            let sealed = byte ^ (key >> 8) as u8;
            key = (u16::from(sealed).wrapping_add(key))
                .wrapping_mul(52845)
                .wrapping_add(22719);
            sealed
        };
        [&[0; BLIND], plain].concat().iter().map(seal).collect()
    }

    /// The code of a glyph: small numbers and operators above 1000.
    fn code(words: &[i32]) -> Vec<u8> {
        let word = |word: &i32| match *word {
            word if word >= 2000 => vec![12, (word - 2000) as u8],
            word if word >= 1000 => vec![(word - 1000) as u8],
            word if word.abs() <= 107 => vec![(word + 139) as u8],
            word => [vec![255], word.to_be_bytes().to_vec()].concat(),
        };
        words.iter().flat_map(word).collect()
    }

    #[derive(Default, Debug, PartialEq)]
    struct Points(Vec<(f32, f32)>);

    impl OutlineBuilder for Points {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.push((x, y));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.0.push((x, y));
        }
        fn quad_to(&mut self, _: f32, _: f32, x: f32, y: f32) {
            self.0.push((x, y));
        }
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, x: f32, y: f32) {
            self.0.push((x, y));
        }
        fn close(&mut self) {}
    }

    #[test]
    fn an_encrypted_program_gives_names_and_outlines() {
        const LINE: i32 = 1005;
        const MOVE: i32 = 1021;
        const CLOSE: i32 = 1009;
        const END: i32 = 1014;
        const SIDE: i32 = 1013;
        let side = code(&[0, 50, LINE, 1011]);
        let glyphs = [
            // A line through a part that other glyphs share.
            (
                "A",
                vec![
                    20, 500, SIDE, 0, 10, MOVE, 300, 0, LINE, 0, 1010, CLOSE, END,
                ],
            ),
            (
                "acute",
                vec![5, 100, SIDE, 0, 600, MOVE, 40, 90, LINE, CLOSE, END],
            ),
            // The accent stands at 120 and 200 from the left side of the letter.
            ("Aacute", vec![20, 500, SIDE, 5, 120, 200, 65, 194, 2006]),
            // A flat curve: a point of reference and six points of two curves.
            (
                "two.tnum",
                [
                    vec![0, 500, SIDE, 0, 0, MOVE, 1, 1010],
                    [
                        [10, 5],
                        [0, -5],
                        [10, 0],
                        [10, 5],
                        [10, 0],
                        [10, -5],
                        [10, 0],
                    ]
                    .iter()
                    .flat_map(|[x, y]| [*x, *y, MOVE, 2, 1010])
                    .collect(),
                    vec![50, 60, 0, 3, 1010, 0, 100, LINE, CLOSE, END],
                ]
                .concat(),
            ),
        ];
        let parts = [
            side,
            code(&[0, 1, 2016, 1011]),
            code(&[0, 2, 2016, 1011]),
            code(&[3, 0, 2016, 2017, 2017, 2033, 1011]),
        ];
        let mut private = b"dup /Private 8 dict dup begin /lenIV 4 def\n/Subrs 4 array\n".to_vec();
        for (at, part) in parts.iter().enumerate() {
            let part = encrypted(part, GLYPH);
            private.extend(format!("dup {at} {} RD ", part.len()).bytes());
            private.extend(part);
            private.extend(b" NP\n");
        }
        private.extend(b"ND\n2 index /CharStrings 4 dict dup begin\n");
        for (name, program) in &glyphs {
            let program = encrypted(&code(program), GLYPH);
            private.extend(format!("/{name} {} RD ", program.len()).bytes());
            private.extend(program);
            private.extend(b" ND\n");
        }
        private.extend(b"end\nend\n");
        let mut data =
            b"%!PS-AdobeFont-1.0\n/FontMatrix [0.002 0 0 0.002 0 0] def\ncurrentfile eexec\n"
                .to_vec();
        data.extend(encrypted(&private, PROGRAM));

        let font = Type1::parse(&data).unwrap();
        let drawn = |place: usize| {
            let mut points = Points::default();
            assert!(font.outline(place, &mut points).is_some());
            (font.name(place).unwrap().to_owned(), points.0)
        };
        assert_eq!((font.em, font.len()), (500.0, 4));
        let letter = vec![(20.0, 10.0), (320.0, 10.0), (320.0, 60.0)];
        assert_eq!(drawn(0), ("A".into(), letter.clone()));
        let accent = vec![(140.0, 800.0), (180.0, 890.0)];
        assert_eq!(drawn(2), ("Aacute".into(), [letter, accent].concat()));
        let curves = vec![(0.0, 0.0), (30.0, 5.0), (60.0, 0.0), (60.0, 100.0)];
        assert_eq!(drawn(3), ("two.tnum".into(), curves));
        assert!(Type1::parse(&data[..200]).is_none());
    }
}
