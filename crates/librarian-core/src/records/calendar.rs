//! Date evidence for a merged financial header. Both numeric conventions
//! must support a distinction. Printed dates stay untouched in the paths.

// Galileo's pointing/value.rs supplies full month names in six languages.
// Keep existing English abbreviations. Short aliases such as "set" can be
// financial group labels. The first name in each row remains English.
const MONTHS: [&[&str]; 12] = [
    &[
        "january", "jan", "januar", "jänner", "enero", "janvier", "gennaio", "janeiro",
    ],
    &[
        "february",
        "feb",
        "februar",
        "febrero",
        "février",
        "febbraio",
        "fevereiro",
    ],
    &["march", "mar", "märz", "maerz", "marzo", "mars", "março"],
    &["april", "apr", "abril", "avril", "aprile"],
    &["may", "mai", "mayo", "maggio", "maio"],
    &["june", "jun", "juni", "junio", "juin", "giugno", "junho"],
    &["july", "jul", "juli", "julio", "juillet", "luglio", "julho"],
    &["august", "aug", "agosto", "août", "aout"],
    &[
        "september",
        "sep",
        "sept",
        "septiembre",
        "septembre",
        "settembre",
        "setembro",
    ],
    &[
        "october", "oct", "oktober", "octubre", "octobre", "ottobre", "outubro",
    ],
    &["november", "nov", "noviembre", "novembre", "novembro"],
    &[
        "december",
        "dec",
        "dezember",
        "diciembre",
        "décembre",
        "dicembre",
        "dezembro",
    ],
];

pub(super) fn english_month(word: &str) -> bool {
    MONTHS
        .iter()
        .any(|names| names[0].eq_ignore_ascii_case(word))
}

pub(super) type Date = (u16, u8, u8);

fn date(year: u16, month: u8, day: u8) -> Option<Date> {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        2 => 28 + u8::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=days).contains(&day).then_some((year, month, day))
}

fn month(word: &str) -> Option<u8> {
    if !word.starts_with(char::is_alphabetic) {
        return None;
    }
    let lower = word.to_lowercase();
    MONTHS
        .iter()
        .position(|names| names.contains(&lower.as_str()))
        .map(|i| i as u8 + 1)
}

// Parse the shape separately. An impossible day in a marked header
// deserves review even when the source explicitly declares that header.
fn components(text: &str) -> Option<(Date, bool)> {
    if text.len() > 64
        || !text.starts_with(char::is_alphanumeric)
        || !text.ends_with(char::is_alphanumeric)
    {
        return None;
    }
    let parts: Vec<_> = if text.chars().any(char::is_alphabetic) {
        text.split(|c: char| c.is_whitespace() || matches!(c, '/' | '-' | '.' | ',' | '–'))
            .filter(|part| !part.is_empty())
            .collect()
    } else if let Some(sep) = text.chars().find(|c| matches!(c, '/' | '-' | '.' | '–')) {
        // Numeric dates require matching separators or whitespace alone.
        text.split(sep).map(str::trim).collect()
    } else {
        text.split_whitespace().collect()
    };
    let (a, b, c) = match parts[..] {
        [a, b, c] => (a, b, c),
        [a, de, b, del, c]
            if de.eq_ignore_ascii_case("de")
                && (del.eq_ignore_ascii_case("de") || del.eq_ignore_ascii_case("del"))
                && month(b).is_some() =>
        {
            (a, b, c)
        }
        _ => return None,
    };
    let year = |s: &str| {
        s.parse::<u16>()
            .ok()
            .filter(|y| s.len() == 4 && (1800..=2199).contains(y))
    };
    let number = |s: &str| {
        s.parse::<u8>()
            .ok()
            .filter(|_| s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()))
    };
    if let Some(y) = year(a) {
        return Some(((y, number(b).or_else(|| month(b))?, number(c)?), false));
    }
    let y = year(c)?;
    if let Some(m) = month(a) {
        return Some(((y, m, number(b)?), false));
    }
    if let Some(m) = month(b) {
        return Some(((y, m, number(a)?), false));
    }
    Some(((y, number(a)?, number(b)?), true))
}

// Return [day-first, month-first]. An unambiguous label has the same
// value in each position. Unsupported syntax contributes no date evidence.
pub(super) fn readings(text: &str) -> Result<Option<[Date; 2]>, ()> {
    let Some(((y, first, second), reversible)) = components(text) else {
        return Ok(None);
    };
    let mdy = date(y, first, second);
    let dmy = if reversible {
        date(y, second, first)
    } else {
        None
    };
    Ok(Some([dmy.or(mdy).ok_or(())?, mdy.or(dmy).ok_or(())?]))
}

pub(super) fn distinct<'a>(mut labels: impl Iterator<Item = &'a str>) -> bool {
    let Some(first) = labels.next().and_then(|s| readings(s).ok().flatten()) else {
        return false;
    };
    let mut different = [false; 2];
    for label in labels {
        let Ok(Some(pair)) = readings(label) else {
            return false;
        };
        for i in 0..2 {
            different[i] |= pair[i] != first[i];
        }
    }
    different == [true; 2]
}

#[test]
fn distinct_dates_require_valid_evidence_under_both_conventions() {
    for (a, b, expected) in [
        ("Feb. 29, 1900", "28 Feb 1900", false),
        ("29 février 2000", "2000-02-28", true),
        ("30 de abril de 2023", "31 de abril de 2023", false),
        ("31 de dezembro de 2023", "31 de diciembre del 2022", true),
        ("Nov. 30, 2023", "30/11/2023", false),
        ("31 DÉCEMBRE 2023", "2023-12-31", false),
        ("3/4/2023", "2023-03-04", false),
        ("3/4/2023", "3 April 2023", false),
        ("3/4/2023", "04/03/2023", true),
        ("3/4/2023", "03/04/2023", false),
        ("12/31/2024", "31/12/2024", false),
        ("Set 1 2024", "Set 2 2024", false),
        ("2023--12-31", "2022-12-31", false),
        ("1,2,2024", "1,2,2023", false),
        ("31.03.2023", "31.03.2022", true),
    ] {
        assert_eq!(distinct([a, b].into_iter()), expected, "{a} {b}");
    }
    assert!(!distinct(
        ["1 Aug 2023", "1 Aug 2022", "2024-02-30"].into_iter()
    ));
}
