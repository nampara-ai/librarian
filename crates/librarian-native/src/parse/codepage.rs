//! Fonts whose letters were stored in the code page of another script or region.
use super::fluency::{self, Fluency};
use encoding_rs::{
    Encoding, KOI8_R, WINDOWS_874, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252, WINDOWS_1253,
    WINDOWS_1254, WINDOWS_1257, X_MAC_CYRILLIC,
};
use librarian_core::layout::{DocumentInput, Origin, Restoration, Restored, Word};
use unicode_normalization::char::is_combining_mark;

const CLEAR: f32 = 0.5;
const PAGES: [&Encoding; 8] = [
    WINDOWS_1251,
    WINDOWS_1253,
    WINDOWS_1250,
    WINDOWS_1257,
    WINDOWS_1254,
    WINDOWS_874,
    KOI8_R,
    X_MAC_CYRILLIC,
];

fn byte(c: char) -> Option<u8> {
    if let code @ 0..=0xff = u32::from(c) {
        return u8::try_from(code).ok();
    }
    let mut held = [0; 4];
    let (bytes, _, lost) = WINDOWS_1252.encode(c.encode_utf8(&mut held));
    match *bytes {
        [byte] if !lost => Some(byte),
        _ => None,
    }
}

fn read(text: &str, page: &'static Encoding) -> Option<String> {
    let bytes: Vec<u8> = text.chars().map(byte).collect::<Option<_>>()?;
    let read = page.decode_without_bom_handling_and_without_replacement(&bytes)?;
    (read.chars().count() == bytes.len() && !read.contains(char::is_control))
        .then(|| read.into_owned())
}

/// Whether a sign stands where only letters can.
fn split(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let odd = |c: char| {
        !c.is_alphanumeric() && !c.is_ascii() && !is_combining_mark(c) && !"’‘“”«»–—…·".contains(c)
    };
    let lettered = |c: Option<&char>| c.is_some_and(|c| c.is_alphabetic());
    (0..chars.len()).any(|at| {
        let before = at.checked_sub(1).and_then(|before| chars.get(before));
        odd(chars[at]) && (lettered(before) || lettered(chars.get(at + 1)))
    })
}

/// Read the fonts that spell no language with the code page under which they do.
pub fn mend(input: &mut DocumentInput, margins: &mut [Option<f32>]) {
    for (font, margin) in margins.iter_mut().enumerate() {
        if !fluency::foreign(*margin) {
            continue;
        }
        let ours = |word: &Word| {
            word.font as usize == font && word.origin == Origin::Native && word.excluded.is_none()
        };
        let words = || input.pages.iter().flat_map(|page| &page.words);
        let best = PAGES
            .into_iter()
            .filter_map(|page| {
                let mut fluency = Fluency::default();
                let (mut all, mut bad) = (0, 0);
                for word in words().filter(|word| ours(word)) {
                    all += 1;
                    match read(&word.text, page) {
                        Some(text) if !split(&text) => fluency.add(&text),
                        _ => bad += 1,
                    }
                }
                let margin = fluency.margin()?;
                let known = 1.0 - bad as f32 / all as f32;
                (bad * 20 <= all && margin >= CLEAR).then_some((margin, page, known))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((found, page, certainty)) = best else {
            continue;
        };
        let mut characters = 0;
        for word in input.pages.iter_mut().flat_map(|page| &mut page.words) {
            if ours(word)
                && let Some(text) = read(&word.text, page)
            {
                let pairs = word.text.chars().zip(text.chars());
                characters += pairs.filter(|(old, new)| old != new).count() as u32;
                word.text = text;
            }
        }
        *margin = Some(found);
        if let Some(font) = input.fonts.get_mut(font) {
            font.restored = Some(Restored {
                by: Restoration::CodePage,
                certainty,
                characters,
            });
        }
    }
}
