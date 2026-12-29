//! A second opinion on the characters that a font names: what can be told of its
//! glyphs without the text layer and without the names.
use super::{
    Finding, Ink, PROVEN, Sighting, Trust, Typeface, astray,
    program::{Cage, akin, apart, single, sketches},
    sketch::{self, Form, SURE, grown, likeness},
};
use unicode_normalization::UnicodeNormalization;

/// What the second opinion makes of a glyph.
#[derive(Clone, Copy, PartialEq)]
pub enum Vouch {
    /// The page does not show the new character well enough to replace a usable one.
    Unproven,
    For,
    Against,
    Neither,
}

/// Whether an outline has as many parts and holes as a character. Asked only of
/// those that keep their form in nearly every typeface.
pub(super) fn formed(c: char, form: Form) -> Option<bool> {
    let mut letter = None;
    let mut accent = None;
    for part in c.nfd() {
        let apart = match part {
            '\u{300}'..='\u{304}' | '\u{306}' | '\u{307}' | '\u{30b}' | '\u{30c}' => 1,
            '\u{308}' => 2,
            _ if letter.is_none() => {
                letter = Some(part);
                continue;
            }
            _ => return None,
        };
        if accent.replace(apart).is_some() {
            return None;
        }
    }
    let (letter, accent) = (letter?, accent.unwrap_or(0));
    if form.parts <= accent {
        return Some(false);
    }
    let form = (form.parts - accent, form.holes);
    Some(match letter {
        // The accent takes the place of the dot.
        'i' | 'j' if accent > 0 => form == (1, 0),
        'i' | 'j' | '!' | '?' | '¡' | '¿' | ':' | ';' | '=' => form == (2, 0),
        '"' | '“' | '”' | '„' | '«' | '»' => form == (2, 0),
        'C' | 'E'..='J' | 'L'..='N' | 'S'..='V' | 'X'..='Z' => form == (1, 0),
        'c' | 'f' | 'h' | 'l'..='n' | 'r'..='v' | 'x'..='z' | 'ı' => form == (1, 0),
        '1' | '2' | '3' | '5' | '7' => form == (1, 0),
        '(' | ')' | '[' | ']' | '{' | '}' | '/' | '\\' | '|' | '<' | '>' => form == (1, 0),
        '+' | '-' | '–' | '—' | '−' | '×' | '¬' => form == (1, 0),
        ',' | '.' | '\'' | '‘' | '’' | '·' | '•' => form == (1, 0),
        'A' | 'D' | 'O' | 'a' | 'b' | 'd' | 'e' | 'o'..='q' | 'ð' | 'þ' | '°' => form == (1, 1),
        '4' | '6' | '9' | 'P' | 'R' | 'Þ' => form.0 == 1 && form.1 <= 1,
        '0' => form.1 > 0,
        '8' => form == (1, 2),
        '÷' | '…' => form == (3, 0),
        '¼' | '½' | '¾' => form.0 >= 3,
        _ => return None,
    })
}

/// Whether a glyph is a digit of the Arabic scripts. Such fonts give it the code of
/// the European digit as well, whose holes it does not have.
fn eastern(texts: &[String]) -> bool {
    let digit = |c| matches!(c, '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}');
    texts.iter().any(|text| single(text).is_some_and(digit))
}

/// Whether an outline shows the letters of a ligature: it stands on the line, is as
/// high as a letter and has one stroke for each of them.
fn joined(text: &str, sketch: &sketch::Sketch, cage: Cage) -> Option<bool> {
    let slim = |c| matches!(c, 'f' | 'i' | 'j' | 'l' | 't');
    let letters = text.chars().filter(|c| slim(*c)).count();
    (letters > 1 && letters == text.chars().count()).then(|| {
        let [_, low, _, high] = cage;
        (-0.35..0.1).contains(&low) && high > 0.5 && sketch.strokes(cage) == letters
    })
}

/// Whether one drawing can stand for both characters.
fn interchangeable(one: char, other: char) -> bool {
    akin(one, other.encode_utf8(&mut [0; 4]))
        || ["Il|1", "O0o"]
            .iter()
            .any(|set| set.contains(one) && set.contains(other))
}

/// Whether the sound fonts of the document give a drawing to this character.
pub(super) fn borne(others: &[Typeface], cage: Cage, cells: &[f32], c: char) -> Option<bool> {
    let sound = others.iter().filter(|other| other.agreed());
    let mut known = sound
        .filter_map(|other| other.calls(cage, cells))
        .peekable();
    known.peek()?;
    Some(known.all(|known| interchangeable(c, known)))
}

/// Whether the text layer has a letter or a digit that could be right. A sign, or
/// a Latin letter for one of another script, only shows a font without a table.
fn plausible(claim: char, text: &str) -> bool {
    let lettered = claim.is_alphanumeric()
        || ('\u{300}'..'\u{2000}').contains(&claim)
        || ('\u{2e80}'..'\u{e000}').contains(&claim);
    lettered && !(claim.is_ascii() && text.chars().all(|c| c >= '\u{370}'))
}

/// Whether a file exchanged two characters on purpose. The scripts of India and
/// its neighbours draw some vowels before the consonant that they follow, and a
/// text layer in the order of speech gives each of the two glyphs the other's
/// character.
fn exchanged(claim: char, text: &str) -> bool {
    let script = |c: char| matches!(c, '\u{900}'..='\u{dff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}');
    script(claim) && text.contains(script)
}

impl Sighting {
    /// The distance from the stored code to the character of the font.
    fn shift(&self) -> Option<i64> {
        let Finding::Refuted(text) = &self.finding else {
            return None;
        };
        let code = |c: char| i64::from(u32::from(c));
        Some(code(single(text)?) - code(self.claim))
    }
}

impl Typeface {
    /// Whether the names and the text layer of a font agree.
    fn agreed(&self) -> bool {
        let sound = self
            .sightings
            .iter()
            .filter(|s| s.finding == Finding::Sound);
        let sound = sound.count();
        self.trusted != Some(Trust::Whole)
            && sound >= PROVEN
            && 3 * sound >= 2 * self.sightings.len()
    }

    /// The character that this font has for a drawing.
    fn calls(&self, cage: Cage, cells: &[f32]) -> Option<char> {
        const SAME: f32 = 0.995;
        let program = self.program.as_ref()?;
        self.sightings.iter().find_map(|seen| {
            let ([place], Finding::Sound) = (&seen.places[..], &seen.finding) else {
                return None;
            };
            let own = program.glyph(*place)?.cage;
            apart(cage, own)?;
            let sketch = sketches(&self.data, &[*place]).pop()??;
            (likeness(&sketch.raster(grown(own)), cells) > SAME).then_some(seen.claim)
        })
    }

    /// Whether the name of a glyph is borne out by anything but itself.
    fn vouch(&self, id: usize, ink: Ink<'_>, others: &[Typeface]) -> Option<Vouch> {
        let seen = &self.sightings[id];
        let program = self.program.as_ref()?;
        let place = match (&seen.shown[..], &seen.places[..], &seen.finding) {
            ([place], ..) | ([], [place], _) => place,
            // They all have the same name.
            ([], [place, ..], Finding::Refuted(_)) => place,
            _ => return None,
        };
        let glyph = program.glyph(*place)?;
        let (text, replaced) = match &seen.finding {
            Finding::Refuted(text) => (&**text, true),
            Finding::Doubted(text) if self.trusted == Some(Trust::Whole) => (&**text, true),
            Finding::Sound => (glyph.texts.first()?.as_str(), false),
            _ => return None,
        };
        let sketch = sketches(&self.data, &[*place]).pop()??;
        let cells = sketch.raster(grown(glyph.cage));
        let mut verdict = None;
        let mut hear = |word: Option<bool>| {
            if let Some(word) = word {
                verdict = Some(verdict.unwrap_or(true) && word);
            }
        };
        if let Some(c) = single(text) {
            if !eastern(&glyph.texts) {
                hear(formed(c, sketch.form(glyph.cage)));
            }
            hear(borne(others, glyph.cage, &cells, c));
        } else {
            hear(joined(text, &sketch, glyph.cage));
        }
        let mut outlines = vec![cells];
        // The font has its own drawing of the claimed character. It must be sound
        // itself, and the page must not show it.
        if replaced && let Some(claimed) = program.named(seen.claim) {
            // Without its outline nothing shows that the page has another glyph.
            let Some(sketch) = sketches(&self.data, &[claimed.place]).pop()? else {
                return Some(Vouch::Against);
            };
            if !eastern(&claimed.texts)
                && formed(seen.claim, sketch.form(claimed.cage)) == Some(false)
            {
                hear(Some(false));
            }
            outlines.push(sketch.raster(grown(glyph.cage)));
        }
        if replaced {
            let mut looked = false;
            let drawn = seen.spots.iter().filter_map(|spot| ink(spot.grown()));
            let view = drawn.inspect(|_| looked = true).find_map(|drawn| {
                let (at, fit) = sketch::shown(&outlines, &drawn, |_, _| false)?;
                (at > 0 || fit >= SURE).then_some(at)
            });
            if outlines.len() > 1 {
                hear(view.map(|at| at == 0));
            }
            // The boxes of characters from a replacement text are made up, and may
            // equal that of any glyph. Only the page itself then tells.
            let usable = !astray(seen.claim) && !glyph.own && (seen.claim != ' ' || looked);
            if self.trusted == Some(Trust::Exceptions) && usable && view.is_none() {
                return Some(Vouch::Unproven);
            }
        }
        // Where the text layer is mostly right, it is a witness too: for the names
        // that it agrees with, and for the letters that it has itself.
        let verdict = match self.trusted == Some(Trust::Exceptions) {
            true if !replaced => verdict.or(Some(true)),
            true if !glyph.own && plausible(seen.claim, text) => verdict.or(Some(false)),
            _ => verdict,
        };
        verdict.map(|good| if good { Vouch::For } else { Vouch::Against })
    }

    /// Whether the names of a font can replace its text layer: most glyphs that can
    /// be checked otherwise bear them out, and none of the replaced ones speaks
    /// against them.
    /// How far the stored codes are from the characters, where several glyphs that
    /// the page has proven agree on it.
    fn shift(&self) -> Option<i64> {
        let proven = |seen: &&Sighting| seen.vouched == Some(Vouch::For);
        let sightings = self.sightings.iter().filter(proven);
        let mut shifts: Vec<(i64, char)> = sightings
            .filter_map(|seen| Some((seen.shift()?, seen.claim)))
            .collect();
        shifts.sort_unstable();
        shifts.dedup();
        let mut alike = shifts
            .chunk_by(|a, b| a.0 == b.0)
            .filter(|same| same.len() >= 3);
        alike
            .next()
            .filter(|_| alike.next().is_none())
            .map(|same| same[0].0)
    }

    pub(super) fn attested(&mut self, ink: Ink<'_>, others: &[Typeface]) -> Vouch {
        let (mut agreed, mut asked) = (0, 0);
        for id in 0..self.sightings.len() {
            if let Finding::Refuted(text) | Finding::Doubted(text) = &self.sightings[id].finding
                && exchanged(self.sightings[id].claim, text)
            {
                return Vouch::Against;
            }
            let vouch = self.sightings[id].vouched;
            let vouch = vouch.or_else(|| self.vouch(id, ink, others));
            let vouch = vouch.unwrap_or(Vouch::Neither);
            let seen = &mut self.sightings[id];
            seen.vouched = Some(vouch);
            agreed += usize::from(vouch == Vouch::For);
            asked += usize::from(matches!(vouch, Vouch::For | Vouch::Against));
            if vouch == Vouch::Against && seen.finding != Finding::Sound {
                return Vouch::Against;
            }
        }
        let shift = self.shift();
        for id in 0..self.sightings.len() {
            let seen = &self.sightings[id];
            let unproven = seen.vouched == Some(Vouch::Unproven);
            if !unproven && !matches!(seen.finding, Finding::Torn(_) | Finding::Doubted(_)) {
                continue;
            }
            // The code of such a glyph points to one of its names.
            let due = shift.and_then(|shift| {
                let code = i64::from(u32::from(seen.claim)) + shift;
                char::from_u32(u32::try_from(code).ok()?)
            });
            let mut named = self.names(&seen.places).into_iter().flatten();
            let named = named.find(|text| due.is_some() && single(text) == due);
            let seen = &mut self.sightings[id];
            if let Some(text) = named {
                seen.finding = Finding::Refuted(text.into());
                seen.vouched = Some(Vouch::For);
                seen.several = false;
            } else if unproven {
                seen.finding = Finding::Silent;
            }
        }
        // Of a name that the file cannot know, only a contradiction would count.
        let own = self.sightings.iter().any(|seen| self.own(seen));
        match agreed * 2 > asked || (asked == 0 && own) {
            true => Vouch::For,
            false => Vouch::Neither,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Form, eastern, exchanged, formed, joined, sketch::Sketch};
    use ttf_parser::OutlineBuilder;

    #[test]
    fn a_letter_without_its_dot_is_no_letter() {
        let form = |parts, holes| Form { parts, holes };
        assert_eq!(formed('i', form(1, 0)), Some(false));
        assert_eq!(formed('i', form(2, 0)), Some(true));
        assert_eq!(formed('8', form(1, 1)), Some(false));
        assert_eq!(formed('í', form(2, 0)), Some(true));
        assert_eq!(formed('ä', form(2, 1)), Some(false));
        assert_eq!(formed('¼', form(2, 0)), Some(false));
        assert_eq!(formed('g', form(1, 2)), None);
    }

    #[test]
    fn an_eastern_digit_need_not_have_the_holes_of_the_european_one() {
        let texts = |set: &str| set.chars().map(String::from).collect::<Vec<_>>();
        assert!(eastern(&texts("0٠۰")) && !eastern(&texts("0O")));
    }

    #[test]
    fn a_ligature_has_a_stroke_for_each_letter() {
        let mut two = Sketch::new(1.0);
        for left in [0.1, 0.4] {
            two.move_to(left, 0.0);
            two.line_to(left + 0.1, 0.0);
            two.line_to(left + 0.1, 0.7);
            two.line_to(left, 0.7);
            two.close();
        }
        let cage = [0.1, 0.0, 0.5, 0.7];
        assert_eq!(joined("ff", &two, cage), Some(true));
        assert_eq!(joined("ffi", &two, cage), Some(false));
        assert_eq!(joined("st", &two, cage), None);
    }

    #[test]
    fn vowels_that_are_drawn_early_are_no_mistake() {
        assert!(exchanged('ি', "ত") && exchanged('क', "ि"));
        assert!(!exchanged('(', "प") && !exchanged(' ', "ํ"));
    }
}
