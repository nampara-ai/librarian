//! Characters painted twice in one place. Charts and maps write a text first
//! with a wide pale pen, as a halo, and then once more over it. Only one text is
//! seen.
use librarian_core::layout::Rect;

/// How many characters back the first copy is looked for: the length of a label.
const REACH: usize = 96;
/// Two copies differ by the rounding of their positions only, in points.
const SAME: f32 = 0.05;
/// Along a line the rounding of the widths adds up. The letter after a repeated
/// one is a repetition too when it is the letter that followed there and stands
/// this near to it, as a share of the size of the type.
const NEXT: f32 = 0.02;
/// A copy covers this share of the first one at least. PDFium cuts the box of a
/// glyph that stands for several letters, such as "LL" or "ppen", into one part
/// for each, and gives all of them the origin of the glyph.
const COVERED: f32 = 0.5;
/// Two different letters stand on each other when their boxes share this much of
/// the area that both take up.
const MIXED: f32 = 0.6;
/// The letters of one glyph at most.
const GLYPH: usize = 3;

/// A character as it was painted.
#[derive(Clone)]
pub struct Copy {
    pub text: char,
    /// Its place in the order of the page.
    pub index: usize,
    /// Where the pen starts. The wide pen of a halo widens the box, not this.
    pub origin: (f32, f32),
    /// The size of the type in points of the page.
    pub size: f32,
    pub bbox: Rect,
    /// The box painted over it. A corrected text often stands on such a box, in
    /// the place of the old one. Its letters are new ones.
    pub under: Option<usize>,
}

#[derive(Default)]
pub struct Halo {
    painted: Vec<(Copy, usize)>,
    /// The character after the one that was last found again.
    next: Option<usize>,
    /// Letters and digits printed on different ones. Two texts in one place are
    /// a mixture that no reader can trust.
    pub mixed: u32,
}

fn alike(a: &Rect, b: &Rect) -> bool {
    [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h]
        .iter()
        .all(|d| d.abs() < 0.001)
}

/// Other scripts have signs that are drawn over the letter before them.
fn plain(c: char) -> bool {
    c.is_ascii_digit() || c.is_uppercase() || c.is_lowercase()
}

impl Halo {
    /// The word that already has this character in this place. `ink` gives the
    /// colour of a character of the page.
    pub fn first(&mut self, new: &Copy, ink: impl Fn(usize) -> Option<[u8; 3]>) -> Option<usize> {
        let again = |at: &usize, apart: f32| {
            self.painted.get(*at).is_some_and(|(old, _)| {
                let least = old.bbox.area().min(new.bbox.area());
                old.text == new.text
                    && old.bbox.intersection_area(&new.bbox) >= COVERED * least
                    && old.under == new.under
                    && (old.origin.0 - new.origin.0).abs() < apart
                    && (old.origin.1 - new.origin.1).abs() < apart
            })
        };
        let (end, next) = (self.painted.len(), self.next.take());
        let at = next
            .filter(|at| again(at, SAME.max(NEXT * new.size)))
            .or_else(|| {
                (end.saturating_sub(REACH)..end)
                    .rev()
                    .find(|at| again(at, SAME))
            })?;
        let (old, word) = &self.painted[at];
        // Two letters of one glyph, such as the ligature "ff", follow each other
        // and are alike in everything.
        let next = old.index + 1 == new.index && alike(&old.bbox, &new.bbox);
        if next && ink(old.index) == ink(new.index) {
            return None;
        }
        self.next = Some(at + 1);
        Some(*word)
    }

    pub fn add(&mut self, copy: Copy, word: usize) {
        let last = &self.painted[self.painted.len().saturating_sub(REACH)..];
        let on = |old: &Copy| {
            let shared = old.bbox.intersection_area(&copy.bbox);
            let glyph = copy.index - old.index < GLYPH && alike(&old.bbox, &copy.bbox);
            old.text != copy.text
                && plain(old.text)
                && old.under == copy.under
                && shared > 0.0
                && shared >= MIXED * (old.bbox.area() + copy.bbox.area() - shared)
                && !glyph
        };
        if plain(copy.text) && last.iter().any(|(old, _)| on(old)) {
            self.mixed += 1;
        }
        self.painted.push((copy, word));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads characters given as text, place, width of the pen and colour.
    fn read(painted: &[(char, f32, f32, u8)]) -> String {
        let mut halo = Halo::default();
        let mut out = String::new();
        for (index, &(text, x, pen, _)) in painted.iter().enumerate() {
            let copy = Copy {
                text,
                index,
                origin: (x, 20.0),
                size: 60.0,
                bbox: Rect {
                    x: x - pen,
                    y: 14.0 - pen,
                    w: 4.0 + 2.0 * pen,
                    h: 6.0 + 2.0 * pen,
                },
                under: None,
            };
            if halo.first(&copy, |i| Some([painted[i].3; 3])).is_none() {
                halo.add(copy, 0);
                out.push(text);
            }
        }
        out
    }

    #[test]
    fn a_text_over_its_halo_is_read_once() {
        // PDFium returns the first letter of the halo, then the whole text.
        let wide = [
            ('h', 0.0, 0.7, 255),
            ('h', 0.0, 0.0, 51),
            ('a', 5.0, 0.0, 51),
        ];
        assert_eq!(read(&wide), "ha");
        let plain = [
            ('1', 0.0, 0.0, 255),
            ('9', 5.0, 0.0, 255),
            ('1', 0.0, 0.0, 51),
            ('9', 5.0, 0.0, 51),
        ];
        assert_eq!(read(&plain), "19");
        assert_eq!(read(&[('7', 0.0, 0.0, 255), ('7', 0.0, 0.0, 51)]), "7");
    }

    #[test]
    fn a_headline_over_its_copy_is_read_once() {
        // The widths of the copy are rounded otherwise, so it runs ahead.
        let mut line: Vec<_> = "hails"
            .chars()
            .zip([0.0, 30.0, 60.0, 75.0, 90.0])
            .map(|(c, x)| (c, x, 0.0, 0))
            .collect();
        for i in 0..5 {
            let (c, x, ..) = line[i];
            line.push((c, x + 0.09 * i as f32, 0.0, 0));
        }
        assert_eq!(read(&line), "hails");
        // A dense row of dots is not a repetition.
        let dots = [('.', 0.0, 0.0, 0), ('.', 0.09, 0.0, 0), ('.', 0.18, 0.0, 0)];
        assert_eq!(read(&dots), "...");
    }

    #[test]
    fn letters_of_one_glyph_stay() {
        // Origin and the part of the box that PDFium gives to each letter.
        let glyphs = [
            ('A', 0.0, 0.0, 10.0),
            ('p', 11.0, 11.0, 8.0),
            ('p', 11.0, 19.0, 8.0),
            ('e', 11.0, 27.0, 8.0),
            ('n', 11.0, 35.0, 8.0),
        ];
        let read = |halo: &mut Halo, from: usize| -> String {
            let letters = glyphs.iter().enumerate();
            let left = letters.filter(|&(at, &(text, origin, x, w))| {
                let copy = Copy {
                    text,
                    index: from + at,
                    origin: (origin, 20.0),
                    size: 16.0,
                    bbox: Rect::new(x, 9.0, w, 11.0),
                    under: None,
                };
                let first = halo.first(&copy, |_| Some([0; 3])).is_none();
                if first {
                    halo.add(copy, 0);
                }
                first
            });
            left.map(|(_, glyph)| glyph.0).collect()
        };
        let mut halo = Halo::default();
        assert_eq!(read(&mut halo, 0), "Appen");
        // The same text painted again is still a repetition.
        assert_eq!(read(&mut halo, 5), "");
    }

    #[test]
    fn a_text_on_a_box_over_the_old_one_is_new() {
        // "2019" was painted over with a box, and "2020" printed on the box.
        let copy = |index: usize, text: char, under| Copy {
            text,
            index,
            origin: (5.0 * (index % 4) as f32, 20.0),
            size: 10.0,
            bbox: Rect::new(5.0 * (index % 4) as f32, 14.0, 4.0, 6.0),
            under,
        };
        let mut halo = Halo::default();
        for (index, text) in "2019".chars().enumerate() {
            halo.add(copy(index, text, Some(0)), 0);
        }
        for (at, text) in "2020".chars().enumerate() {
            let new = copy(4 + at, text, None);
            assert!(halo.first(&new, |_| Some([0; 3])).is_none());
            halo.add(new, 1);
        }
        assert_eq!(halo.mixed, 0);
        // Without the box both can be seen, and neither can be read.
        let mut halo = Halo::default();
        for (index, text) in "2019202".chars().enumerate() {
            let new = copy(index, text, None);
            if halo.first(&new, |_| Some([0; 3])).is_none() {
                halo.add(new, 0);
            }
        }
        assert_eq!(halo.mixed, 1);
    }

    #[test]
    fn both_letters_of_a_ligature_stay() {
        let text = [
            ('o', 0.0, 0.0, 0),
            ('f', 5.0, 0.0, 0),
            ('f', 5.0, 0.0, 0),
            ('e', 10.0, 0.0, 0),
            ('r', 15.0, 0.0, 0),
        ];
        assert_eq!(read(&text), "offer");
    }
}
