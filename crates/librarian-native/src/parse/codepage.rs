use super::fluency::{self, Fluency};
use encoding_rs::{
    Encoding, KOI8_R, WINDOWS_874, WINDOWS_1250, WINDOWS_1251, WINDOWS_1252, WINDOWS_1253,
    WINDOWS_1254, WINDOWS_1257, X_MAC_CYRILLIC,
};
use librarian_core::layout::{DocumentInput, Origin, Word};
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
                (bad * 20 <= all && margin >= CLEAR).then_some((margin, page))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((found, page)) = best else {
            continue;
        };
        for word in input.pages.iter_mut().flat_map(|page| &mut page.words) {
            if ours(word)
                && let Some(text) = read(&word.text, page)
            {
                word.text = text;
            }
        }
        *margin = Some(found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::fluency::{doubt, foreign, margins};
    use serde_json::json;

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
        doubt(&mut input, &foreign);
        assert_eq!(input.pages[0].doubtful as usize, shifted.split(' ').count());
    }
}
