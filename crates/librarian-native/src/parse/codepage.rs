//! Fonts whose letters were stored in the code page of another script or region.
use super::{
    fluency::{self, Fluency},
    keyed::{self, Keys},
};
use encoding_rs::{
    Encoding, KOI8_R, MACINTOSH, WINDOWS_874, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252,
    WINDOWS_1253, WINDOWS_1254, WINDOWS_1257, X_MAC_CYRILLIC,
};
use librarian_core::layout::{DocumentInput, Origin, Restoration, Restored, Word};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// A reading is taken from this margin on. That of a wrong page is far below zero.
const CLEAR: f32 = 0.2;

/// Where the characters of the file come from: a table that names each code as Windows
/// or as the Macintosh does it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    Windows,
    Macintosh,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Common(&'static Encoding),
    /// The characters from a code on. A blank stands for a code without one.
    Listed(u8, &'static str),
    /// A Vietnamese vowel and the code of its marks behind it.
    Marked,
    /// The keys of a typeface for Bengali or Hindi.
    Keyed(Keys),
}

const GREEK: Page = Page::Listed(
    0x80,
    "Ä¹²É³ÖÜ΅àâä΄¨çéèêë£™îï•½‰ôö¦€ùûü†ΓΔΘΛΞΠß®©ΣΪ§≠°·Α±≤≥¥ΒΕΖΗΙΚΜΦΫΨΩάΝ¬ΟΡ≈Τ«»…\u{a0}ΥΧΆΈœ–―“”‘’÷ΉΊΌΎέήίόΏύαβψδεφγηιξκλμνοπώρστθωςχυζϊϋΐΰ\u{ad}",
);
const GEORGIAN: Page = Page::Listed(0xc0, "აბგდევზჱთიკლმნჲოპჟრსტჳუფქღყშჩცძწჭხჴჯჰჵ");
/// The order without the letters that are no longer written.
const ACADEMY: Page = Page::Listed(0xc0, "აბგდევზთიკლმნოპჟრსტუფქღყშჩცძწჭხჯჰჱჲჳჴჵჶ");
const ARMENIAN: Page = Page::Listed(
    0xa2,
    "և։)(»«—.՝,-֊…՜՛՞ԱաԲբԳգԴդԵեԶզԷէԸըԹթԺժԻիԼլԽխԾծԿկՀհՁձՂղՃճՄմՅյՆնՇշՈոՉչՊպՋջՌռՍսՎվՏտՐրՑցՒւՓփՔքՕօՖֆ՚",
);
/// The Vietnamese standard TCVN 5712.
const NATIONAL: Page = Page::Listed(
    0xa1,
    "ĂÂÊÔƠƯĐăâêôơưđẰ\u{300}\u{309}\u{303}\u{301}\u{323}àảãáạẲằẳẵắẴẮẦẨẪẤỀặầẩẫấậèỂẻẽéẹềểễếệìỉỄẾỒĩíịòỔỏõóọồổỗốộờởỡớợùỖủũúụừửữứựỳỷỹýỵ",
);
const READINGS: [(Source, Page); 20] = [
    (Source::Windows, Page::Common(WINDOWS_1251)),
    (Source::Windows, Page::Common(WINDOWS_1253)),
    (Source::Windows, Page::Common(WINDOWS_1250)),
    (Source::Windows, Page::Common(WINDOWS_1257)),
    (Source::Windows, Page::Common(WINDOWS_1254)),
    (Source::Windows, Page::Common(WINDOWS_874)),
    (Source::Windows, Page::Common(KOI8_R)),
    (Source::Windows, Page::Common(X_MAC_CYRILLIC)),
    (Source::Windows, GEORGIAN),
    (Source::Windows, ACADEMY),
    (Source::Windows, ARMENIAN),
    (Source::Windows, NATIONAL),
    (Source::Windows, Page::Marked),
    (Source::Windows, Page::Keyed(Keys::Bijoy)),
    (Source::Windows, Page::Keyed(Keys::Kruti)),
    (Source::Windows, Page::Keyed(Keys::KrutiPlain)),
    (Source::Macintosh, GREEK),
    (Source::Macintosh, Page::Common(WINDOWS_1253)),
    (Source::Macintosh, Page::Common(X_MAC_CYRILLIC)),
    (Source::Macintosh, Page::Common(WINDOWS_1251)),
];

/// The codes behind a word, two for a character that can stand for either of them.
fn codes(text: &str, source: Source) -> Option<Vec<(u8, Option<u8>)>> {
    let mut held = [0; 4];
    let mut one = |c: char, page: &'static Encoding| {
        let (bytes, _, lost) = page.encode(c.encode_utf8(&mut held));
        (!lost && bytes.len() == 1).then(|| bytes[0])
    };
    let own = |c: char| u8::try_from(u32::from(c)).ok();
    if source == Source::Windows {
        let read = |c| Some((own(c).or_else(|| one(c, WINDOWS_1252))?, None));
        return text.chars().map(read).collect();
    }
    // Two ligatures have a code on the Macintosh, and PDFium writes their letters.
    let whole = matches!(text, "fi" | "fl") || !text.is_ascii();
    let mut chars = text.chars().peekable();
    let mut found = Vec::new();
    while let Some(c) = chars.next() {
        let joined = (c == 'f' && whole).then(|| chars.peek().copied()).flatten();
        found.push(match (c, joined) {
            (_, Some('i')) => {
                chars.next();
                (0xde, None)
            }
            (_, Some('l')) => {
                chars.next();
                (0xdf, None)
            }
            ('¤', _) => (0xdb, None),
            _ if c.is_ascii() => (own(c)?, None),
            // PDF leaves out the signs of mathematics. Their codes stay as they are.
            _ => match (one(c, MACINTOSH), own(c)) {
                (Some(code), other) => (code, other),
                (None, other) => (other?, None),
            },
        });
    }
    Some(found)
}

/// The mark of a Vietnamese vowel for the letters that it can follow.
fn marked(letter: char, code: char) -> Option<char> {
    let marks = match code.to_lowercase().next()? {
        'ù' => "\u{301}",
        'ø' => "\u{300}",
        'û' => "\u{309}",
        'õ' => "\u{303}",
        'ï' => "\u{323}",
        'â' => "\u{302}",
        'á' => "\u{302}\u{301}",
        'à' => "\u{302}\u{300}",
        'å' => "\u{302}\u{309}",
        'ã' => "\u{302}\u{303}",
        'ä' => "\u{302}\u{323}",
        'ê' => "\u{306}",
        'é' => "\u{306}\u{301}",
        'è' => "\u{306}\u{300}",
        'ú' => "\u{306}\u{309}",
        'ü' => "\u{306}\u{303}",
        'ë' => "\u{306}\u{323}",
        _ => return None,
    };
    let mut whole = std::iter::once(letter).chain(marks.chars()).nfc();
    whole.next().filter(|_| whole.next().is_none())
}

/// Vietnamese as the fonts of VNI have it: `Tònh` for `Tịnh`, `Thaân` for `Thân`.
fn vietnamese(codes: &[(u8, Option<u8>)]) -> Option<String> {
    const ALONE: &str = "íìæóòôöîñÍÌÆÓÒÔÖÎÑ";
    const LETTERS: &str = "íìỉĩịơưỵđÍÌỈĨỊƠƯỴĐ";
    let mut text = String::new();
    for (code, _) in codes {
        let c = Page::Common(WINDOWS_1252).letter(*code)?;
        if let Some(whole) = text.chars().next_back().and_then(|last| marked(last, c)) {
            text.pop();
            text.push(whole);
        } else {
            let at = ALONE.chars().position(|own| own == c);
            text.push(at.and_then(|at| LETTERS.chars().nth(at)).unwrap_or(c));
        }
    }
    Some(text)
}

impl Page {
    fn marked(self) -> bool {
        matches!(self, Self::Marked)
    }

    fn letter(self, code: u8) -> Option<char> {
        let page = match self {
            Self::Listed(first, list) if code >= first => {
                let c = list.chars().nth(usize::from(code - first));
                return c.filter(|c| *c != ' ');
            }
            Self::Common(page) => page,
            _ => WINDOWS_1252,
        };
        let held = [code];
        let text = page.decode_without_bom_handling_and_without_replacement(&held)?;
        text.chars().next().filter(|c| !c.is_control())
    }

    fn read(self, codes: &[(u8, Option<u8>)]) -> Option<String> {
        if self.marked() {
            return vietnamese(codes);
        }
        let read = |(code, other): &(u8, Option<u8>)| {
            let known = self.letter(*code);
            known.or_else(|| self.letter((*other)?))
        };
        codes.iter().map(read).collect()
    }
}

/// A word in another reading. A character that is lost in the file stays lost.
fn read(text: &str, (source, page): (Source, Page)) -> Option<String> {
    if let Page::Keyed(keys) = page {
        return Some(keyed::read(text, keys));
    }
    let mut parts = Vec::new();
    for part in text.split(char::REPLACEMENT_CHARACTER) {
        parts.push(page.read(&codes(part, source)?)?);
    }
    Some(parts.join("\u{fffd}"))
}

/// Some typefaces tell by their names how the letters are stored. Vietnamese ones whose
/// names end in H have capitals for the small letters.
fn named(font: &str) -> Option<(Source, Page, bool)> {
    if let Some(keys) = keyed::named(font) {
        return Some((Source::Windows, Page::Keyed(keys), false));
    }
    let name = font.split_once('+').map_or(font, |(_, name)| name);
    let family = name.split(['-', ',', ' ']).next().unwrap_or(name);
    if name.starts_with("VNI-") || name.starts_with("VNT-") {
        return Some((Source::Windows, Page::Marked, false));
    }
    let national = name.trim_start_matches('.').starts_with("Vn");
    (national && name.starts_with(['.', 'V']))
        .then(|| (Source::Windows, NATIONAL, family.ends_with('H')))
}

/// Whether a sign stands where only letters can.
fn split(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let odd = |c: char| {
        !c.is_alphanumeric()
            && !c.is_ascii()
            && !is_combining_mark(c)
            && !"’‘“”«»–—…·।॥॰\u{200c}\u{200d}\u{fffd}".contains(c)
    };
    let lettered = |c: Option<&char>| c.is_some_and(|c| c.is_alphabetic());
    (0..chars.len()).any(|at| {
        let before = at.checked_sub(1).and_then(|before| chars.get(before));
        odd(chars[at]) && (lettered(before) || lettered(chars.get(at + 1)))
    })
}

/// Whether no language writes a word so: with a sign between its letters, or with three
/// letters or more of which none is a letter without a mark.
fn alien(text: &str) -> bool {
    let mut letters = text.chars().filter(|c| c.is_alphabetic());
    let strange =
        letters.clone().count() >= 3 && letters.all(|c| ('\u{80}'..'\u{250}').contains(&c));
    strange || split(text)
}

/// Whether the few words of a font are wrong as they stand, and whole in the reading that
/// another font of the file has.
fn shared<'a>(words: impl Iterator<Item = &'a Word>, reading: (Source, Page)) -> bool {
    let (mut wrong, mut open) = (0, 0);
    for word in words {
        if !read(&word.text, reading).is_some_and(|text| !split(&text)) {
            return false;
        }
        match alien(&word.text) {
            true => wrong += 1,
            false => open += usize::from(!word.text.is_ascii()),
        }
    }
    wrong > 0 && wrong >= open
}

/// The margin of the words in another reading, and how many of them have one.
fn tried<'a>(words: impl Iterator<Item = &'a Word>, reading: (Source, Page)) -> Option<(f32, f32)> {
    let mut fluency = Fluency::default();
    let (mut all, mut bad) = (0, 0);
    for word in words {
        all += 1;
        match read(&word.text, reading) {
            Some(text) if !split(&text) => fluency.add(&text),
            _ => bad += 1,
        }
    }
    let margin = fluency.margin()?;
    (bad * 20 <= all).then_some((margin, 1.0 - bad as f32 / all as f32))
}

/// Put another text into a word, and its raised parts at their new places.
fn renew(word: &mut Word, read: impl Fn(&str) -> Option<String>) -> u32 {
    let Some(text) = read(&word.text) else {
        return 0;
    };
    let old = std::mem::take(&mut word.text);
    let place = |at: u32| {
        let part = old.get(..at as usize).and_then(&read);
        let mut at = part.map_or(text.len(), |part| part.len().min(text.len()));
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at as u32
    };
    word.superscript_start = word.superscript_start.map(place);
    for run in &mut word.scripts {
        (run.start, run.end) = (place(run.start), place(run.end));
    }
    let kept = old
        .chars()
        .zip(text.chars())
        .filter(|(old, new)| old == new);
    let count = text.chars().count() - kept.count();
    word.text = text;
    count as u32
}

/// Read the fonts that spell no language with the code page under which they do, and
/// those of Vietnamese typefaces with their own.
pub fn mend(input: &mut DocumentInput, margins: &mut [Option<f32>]) {
    let names: Vec<_> = input.fonts.iter().map(|font| named(&font.name)).collect();
    let native = |word: &&Word| word.origin == Origin::Native && word.excluded.is_none();
    // All fonts are judged by the words of the file, before any of them is read anew.
    let judged = margins.iter().enumerate().map(|(font, margin)| {
        let words = || {
            input
                .pages
                .iter()
                .flat_map(|page| &page.words)
                .filter(native)
        };
        let name = names.get(font).copied().flatten();
        if let Some((source, page, _)) = name {
            // A heading alone has too few letters to judge by.
            let kin = |word: &&Word| {
                let name = names.get(word.font as usize).copied().flatten();
                name.is_some_and(|(_, other, _)| other == page)
            };
            let mut stored = Fluency::default();
            words().filter(kin).for_each(|word| stored.add(&word.text));
            let stored = stored.margin().unwrap_or(f32::MAX);
            let mut pages = vec![page];
            if page == Page::Keyed(Keys::Kruti) {
                pages.push(Page::Keyed(Keys::KrutiPlain));
            }
            let found = pages.into_iter().filter_map(|page| {
                let (margin, known) = tried(words().filter(kin), (source, page))?;
                (margin > stored.max(-0.1)).then_some((margin, (source, page), known))
            });
            found.max_by(|a, b| a.0.total_cmp(&b.0))
        } else if fluency::foreign(*margin) {
            let ours = |word: &&Word| word.font as usize == font;
            let readings = READINGS.into_iter().filter_map(|reading| {
                let (margin, known) = tried(words().filter(ours), reading)?;
                (margin >= CLEAR).then_some((margin, reading, known))
            });
            readings.max_by(|a, b| a.0.total_cmp(&b.0))
        } else {
            None
        }
    });
    let mut judged: Vec<_> = judged.collect();
    // A headline alone has too few letters to judge by.
    let mut known: Vec<_> = judged.iter().flatten().copied().collect();
    known.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (font, (margin, best)) in margins.iter().zip(&mut judged).enumerate() {
        let open = best.is_none() && margin.is_none_or(|margin| margin < 0.0);
        if open && names.get(font).copied().flatten().is_none() {
            let words = || {
                let words = input.pages.iter().flat_map(|page| &page.words);
                words
                    .filter(native)
                    .filter(|word| word.font as usize == font)
            };
            *best = known.iter().copied().find(|own| shared(words(), own.1));
        }
    }
    for (font, (margin, best)) in margins.iter_mut().zip(judged).enumerate() {
        let name = names.get(font).copied().flatten();
        let Some((found, reading, certainty)) = best else {
            // The parser keeps a soft hyphen for the letter that Bijoy has there.
            if matches!(name, Some((_, Page::Keyed(_), _))) {
                let words = input.pages.iter_mut().flat_map(|page| &mut page.words);
                for word in words.filter(|word| word.font as usize == font) {
                    renew(word, |text| Some(text.replace('\u{ad}', "-")));
                }
            }
            continue;
        };
        let capital = name.is_some_and(|(_, _, capital)| capital);
        let whole = |text: &str| {
            let text = read(text, reading)?;
            Some(if capital { text.to_uppercase() } else { text })
        };
        let ours = |word: &&mut Word| {
            word.font as usize == font && word.origin == Origin::Native && word.excluded.is_none()
        };
        let words = input.pages.iter_mut().flat_map(|page| &mut page.words);
        let characters: u32 = words.filter(ours).map(|word| renew(word, whole)).sum();
        *margin = Some(found);
        if let Some(font) = input.fonts.get_mut(font).filter(|_| characters > 0) {
            font.restored = Some(Restored {
                by: Restoration::CodePage,
                certainty,
                characters,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::fluency::{Fluency, doubt, foreign, margins};
    use serde_json::json;

    #[test]
    fn letters_borrowed_from_the_other_alphabet_do_not_make_a_text_foreign() {
        let margin = |text: &str| {
            let mut words = Fluency::default();
            text.split(' ').for_each(|word| words.add(word));
            words.margin().unwrap()
        };
        let text =
            "інші операційні доходи підприємства за звітний період і адміністративні витрати";
        assert!(margin(text) > 0.0);
        assert!((margin(text) - margin(&text.replace('і', "i"))).abs() < 1e-6);
    }

    #[test]
    fn letters_that_spell_no_language_are_decoded_or_reported() {
        let french = "Le tribunal a rejeté la demande présentée par la société dans le délai fixé";
        let ukrainian = "Суд відхилив позовну заяву товариства подану після закінчення строку";
        let misread = WINDOWS_1252
            .decode_without_bom_handling(&WINDOWS_1251.encode(ukrainian).0)
            .0
            .into_owned();
        let shifted: String = french
            .chars()
            .map(|c| {
                if c == ' ' {
                    c
                } else {
                    char::from_u32(u32::from(c) + 3).unwrap()
                }
            })
            .collect();
        let words: Vec<_> = [french, &misread, &shifted]
            .iter()
            .enumerate()
            .flat_map(|(font, text)| text.split(' ').map(move |word| (font, word)))
            .enumerate()
            .map(|(line, (font, text))| {
                json!({
                    "text": text, "font": font, "line": line, "size": 10.0,
                    "bbox": {"x": 0.0, "y": 0.0, "w": 9.0, "h": 9.0}
                })
            })
            .collect();
        let font = json!({"name": "A", "bold": false, "italic": false, "mono": false});
        let mut input: DocumentInput = serde_json::from_value(json!({
            "format": "librarian.layout-input.v1",
            "fonts": [font, font, font],
            "pages": [{"number": 1, "width": 600.0, "height": 800.0, "words": words,
                "images": [], "rules": [], "text_chars": 200, "bad_chars": 0}]
        }))
        .unwrap();
        let mut margins = margins(&input);
        mend(&mut input, &mut margins);
        let foreign: Vec<bool> = margins.into_iter().map(foreign).collect();
        assert_eq!(foreign, [false, false, true]);
        let text = |font: u32| {
            let words = input.pages[0].words.iter().filter(|w| w.font == font);
            words.map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(text(0), french);
        assert_eq!(text(1), ukrainian);
        assert!(
            input.fonts[1]
                .restored
                .is_some_and(|r| r.by == Restoration::CodePage)
        );
        doubt(&mut input, &foreign);
        assert_eq!(input.pages[0].doubtful as usize, shifted.split(' ').count());
    }

    #[test]
    fn a_heading_is_read_with_the_table_of_the_text_beside_it() {
        let text =
            "Tònh Thaân Nghieäp, ñeå suoát ngaøy nhôù boån phaän vaø nöôùc Vieät Nam ñoäc laäp";
        let words = text.split(' ').map(|text| (0, text));
        let words = words.chain([(1, "Thôøi"), (1, "khoùa")]).enumerate();
        let words = words.map(|(line, (font, text))| {
            json!({
                "text": text, "font": font, "line": line, "size": 10.0,
                "bbox": {"x": 0.0, "y": 0.0, "w": 9.0, "h": 9.0}
            })
        });
        let font =
            |name: &str| json!({"name": name, "bold": false, "italic": false, "mono": false});
        let mut input: DocumentInput = serde_json::from_value(json!({
            "format": "librarian.layout-input.v1",
            "fonts": [font("VNI-Times"), font("VNI-Elephant")],
            "pages": [{"number": 1, "width": 600.0, "height": 800.0,
                "words": words.collect::<Vec<_>>(),
                "images": [], "rules": [], "text_chars": 200, "bad_chars": 0}]
        }))
        .unwrap();
        let mut margins = margins(&input);
        mend(&mut input, &mut margins);
        let words: Vec<_> = input.pages[0]
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        assert_eq!(words[words.len() - 2..], ["Thời", "khóa"]);
        assert_eq!(words[0], "Tịnh");
    }

    #[test]
    fn a_headline_is_read_like_the_other_fonts_of_its_file() {
        let coded = |text: &str| {
            let (codes, _, _) = WINDOWS_1251.encode(text);
            WINDOWS_1252.decode(&codes).0.into_owned()
        };
        let word = |text: &str| Word {
            text: text.into(),
            ..Word::default()
        };
        let reads = |texts: &[&str]| {
            let words: Vec<Word> = texts.iter().map(|text| word(text)).collect();
            shared(words.iter(), READINGS[0])
        };
        assert!(reads(&[
            &coded("Новини"),
            &coded("з"),
            &coded("50-річчям"),
            "2018"
        ]));
        assert!(!reads(&["déjà", "vu"]));
        assert!(!reads(&["25°C", "été"]));
        assert!(!reads(&["Contents"]));
    }

    #[test]
    fn fonts_of_other_regions_are_read_by_their_own_tables() {
        let read = |font: &str, stored: &str| {
            let words = stored.split(' ').enumerate().map(|(line, text)| {
                json!({
                    "text": text, "font": 0, "line": line, "size": 10.0,
                    "bbox": {"x": 0.0, "y": 0.0, "w": 9.0, "h": 9.0}
                })
            });
            let mut input: DocumentInput = serde_json::from_value(json!({
                "format": "librarian.layout-input.v1",
                "fonts": [{"name": font, "bold": false, "italic": false, "mono": false}],
                "pages": [{"number": 1, "width": 600.0, "height": 800.0,
                    "words": words.collect::<Vec<_>>(),
                    "images": [], "rules": [], "text_chars": 200, "bad_chars": 0}]
            }))
            .unwrap();
            input.pages[0].words[0].superscript_start = Some(stored.find(' ').unwrap() as u32);
            let mut margins = margins(&input);
            mend(&mut input, &mut margins);
            let words = &input.pages[0].words;
            assert_eq!(words[0].superscript_start, Some(words[0].text.len() as u32));
            let words: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
            words.join(" ")
        };
        let greek = "ÙË˜ ÌÂ 18 Û˘ÓÔÏÈÎ¿ Ì·ıËÙ¤˜ ÛÂ Ì›· ÁÈÔÚÙ‹, ¤Ó· ·Ú¯·›Ô ÊÂÛÙÈ‚¿Ï ÌÂ ÙË ‚Ô‹ıÂÈ· Î·È Û˘Á¯ÚfiÓˆ˜ ÂÓËÌÂÚÒıËÎ·Ó ÁÈ· ÙË ˙ˆ‹ ÛÙËÓ ·Ú¯·›· ÂÏÏ¿‰· Î·È „˘¯·ÁˆÁ‹ıËÎ·Ó";
        assert_eq!(
            read("GrTimes", greek),
            "της με 18 συνολικά μαθητές σε μία γιορτή, ένα αρχαίο φεστιβάλ με τη βοήθεια και συγχρόνως ενημερώθηκαν για τη ζωή στην αρχαία ελλάδα και ψυχαγωγήθηκαν"
        );
        assert_eq!(
            read(
                "GeoTimes",
                "ÌÉßÉÓ (ÖÞÒÀÅÉ ØÏÍÄÁÉÓ) ÂÀÍÝáÀÃÄÁÉÓ ÒÄÂÉÓÔÒÀÝÉÀ ÌÏÌÆÀÃÄÁÉÓ ÈÀÒÉÙÉ"
            ),
            "მიწის (უძრავი ქონების) განცხადების რეგისტრაცია მომზადების თარიღი"
        );
        assert_eq!(
            read(
                "VNI-Times",
                "Tònh Thaân Nghieäp, ñeå suoát ngaøy nhôù boån phaän vaø nöôùc Vieät Nam ñoäc laäp"
            ),
            "Tịnh Thân Nghiệp, để suốt ngày nhớ bổn phận và nước Việt Nam độc lập"
        );
        let national = "Céng hoµ x· héi chñ nghÜa ViÖt Nam §éc lËp Tù do H¹nh phóc";
        let spoken = "Cộng hoà xã hội chủ nghĩa Việt Nam Độc lập Tự do Hạnh phúc";
        assert_eq!(read(".VnTime", national), spoken);
        assert_eq!(read("ABCDEF+.VnTimeH", national), spoken.to_uppercase());
        let french = "Le tribunal a rejeté la demande présentée par la société dans le délai fixé";
        for font in ["VNI-Times", "SutonnyMJ", "Kruti Dev 010"] {
            assert_eq!(read(font, french), french);
        }
        let bengali = "MYcÖRvZš¿x evsjv‡`k miKvi wkÿv gš¿Yvjq cÖÁvcb mKj cÖwZôv‡bi cÖavb‡K AeMwZ I cÖ‡qvRbxq Kvh©µg MÖn‡Yi Rb¨ Aby‡iva Kiv n‡jv|";
        let spoken = "গণপ্রজাতন্ত্রী বাংলাদেশ সরকার শিক্ষা মন্ত্রণালয় প্রজ্ঞাপন সকল প্রতিষ্ঠানের প্রধানকে অবগতি ও প্রয়োজনীয় কার্যক্রম গ্রহণের জন্য অনুরোধ করা হলো।";
        assert_eq!(read("ABCDEF+SutonnyMJ,Bold", bengali), spoken);
        assert_eq!(read("F1", bengali), spoken);
        let hindi = "Hkkjr ljdkj }kjk tkjh vkns'k ds vuqlkj lHkh fo|ky;ksa esa Nk=ksa dks fu%'kqYd f'k{kk nh tk;sxhA /keZ vkSj f'k\"Vkpkj dk ikyu fdz;kA";
        let spoken = "भारत सरकार द्वारा जारी आदेश के अनुसार सभी विद्यालयों में छात्रों को निःशुल्क शिक्षा दी जायेगी। धर्म और शिष्टाचार का पालन क्रिया।";
        assert_eq!(read("Kruti Dev 010", hindi), spoken);
        // Word puts curly quotes for the straight ones, and the typefaces differ there.
        let single = hindi.replace('\'', "’").replace('"', "”");
        assert_eq!(read("Kruti Dev 016", &single), spoken);
        let double = hindi.replace('\'', "”").replace('"', "’");
        assert_eq!(read("Kruti Dev 010", &double), spoken);
    }
}
