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
}

#[derive(Default)]
pub struct Halo {
    painted: Vec<(Copy, usize)>,
    /// The character after the one that was last found again.
    next: Option<usize>,
}

impl Halo {
    /// The word that already has this character in this place. `ink` gives the
    /// colour of a character of the page.
    pub fn first(&mut self, new: &Copy, ink: impl Fn(usize) -> Option<[u8; 3]>) -> Option<usize> {
        let again = |at: &usize, apart: f32| {
            self.painted.get(*at).is_some_and(|(old, _)| {
                old.text == new.text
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
        let (a, b) = (&old.bbox, &new.bbox);
        let alike = [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h]
            .iter()
            .all(|d| d.abs() < 0.001);
        let ligature = old.index + 1 == new.index && alike && ink(old.index) == ink(new.index);
        if ligature {
            return None;
        }
        self.next = Some(at + 1);
        Some(*word)
    }

    pub fn add(&mut self, copy: Copy, word: usize) {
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
