//! Printed values: which words of a region form a value of the wanted sort, and
//! what they mean. The printed words are always kept beside the meaning.
use super::{
    habits::{self, Habits},
    letter::{CODES, SIGNS},
    shape::{Field, Kind},
    text,
};
use serde_json::{Number, Value, json};
use std::ops::Range;

/// What a field's name and type lead us to expect in print.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sort {
    Amount,
    /// An amount of money, which a percentage is not.
    Money,
    Date,
    Code,
    Email,
    Phone,
    Mark,
    Text,
}

impl Sort {
    pub fn counts(self) -> bool {
        matches!(self, Sort::Amount | Sort::Money)
    }
}

/// Whether a field asks for money and says nothing of a rate.
fn money(field: &Field) -> bool {
    const MONEY: &[&str] = &[
        "amount", "total", "subtotal", "tax", "price", "balance", "fee", "cost", "payment",
        "salary", "premium", "charge", "wages", "freight", "shipping", "duty", "due", "paid",
        "deposit", "revenue",
    ];
    const OTHER: &[&str] = &[
        "rate",
        "percent",
        "percentage",
        "pct",
        "ratio",
        "share",
        "interest",
        "margin",
        "yield",
        "quantity",
        "count",
        "number",
        "weight",
        "days",
        "year",
    ];
    let words = text::tokens(&field.name);
    let has = |any: &[&str]| words.iter().any(|w| any.contains(&w.as_str()));
    let about = field.about.to_lowercase();
    has(MONEY) && !has(OTHER) && !about.contains("percent") && !about.contains('%')
}

pub fn expected(field: &Field) -> Sort {
    match field.kind {
        Kind::Number | Kind::Integer if money(field) => return Sort::Money,
        Kind::Number | Kind::Integer => return Sort::Amount,
        Kind::Boolean => return Sort::Mark,
        Kind::Date => return Sort::Date,
        Kind::Choice(_) | Kind::Object(_) | Kind::List(_) => return Sort::Text,
        Kind::Text => {}
    }
    let words = text::tokens(&field.name);
    let has = |any: &[&str]| words.iter().any(|w| any.contains(&w.as_str()));
    let last = words.last().map_or("", String::as_str);
    if has(&["email"]) {
        Sort::Email
    } else if has(&["phone", "fax"]) && !has(&["type", "name"]) {
        Sort::Phone
    } else if has(&["date", "birth", "dob"]) && !has(&["place", "name", "type", "format"]) {
        Sort::Date
    } else if [
        "name",
        "description",
        "type",
        "status",
        "title",
        "address",
        "city",
        "street",
        "country",
        "unit",
        "label",
        "method",
        "reason",
        "comment",
        "note",
        "terms",
        "term",
        "basis",
        "category",
        "source",
        "details",
    ]
    .contains(&last)
    {
        Sort::Text
    } else if has(&[
        "amount", "total", "price", "balance", "fee", "cost", "subtotal", "payment", "discount",
        "salary", "premium", "charge", "wages",
    ]) && !has(&["number", "identifier", "method", "terms", "code"])
    {
        if money(field) {
            Sort::Money
        } else {
            Sort::Amount
        }
    } else if [
        "number",
        "identifier",
        "code",
        "zip",
        "ein",
        "ssn",
        "vin",
        "npi",
        "cusip",
        "isin",
        "iban",
        "bic",
        "swift",
        "sku",
    ]
    .contains(&last)
    {
        Sort::Code
    } else {
        Sort::Text
    }
}

fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| matches!(c, ',' | ';' | ':' | '"' | '“' | '”' | '|' | '_'))
}

/// The amount a run of characters prints, or none. `comma` says that this
/// document uses the comma as its decimal mark.
pub fn amount(printed: &str, comma: bool) -> Option<f64> {
    let s = printed.trim();
    let lower = s.to_lowercase();
    let mut body = lower.as_str();
    let mut negative = false;
    for end in ["cr", "credit"] {
        if let Some(rest) = body.strip_suffix(end) {
            body = rest.trim_end();
            negative = true;
        }
    }
    let mut digits = String::new();
    let mut open = false;
    let mut closed = false;
    let mut letters = String::new();
    for c in body.chars() {
        match c {
            '0'..='9' => {
                if closed {
                    return None;
                }
                digits.push(c);
            }
            '.' | ',' => digits.push(c),
            '\'' | '’' | ' ' | '\u{a0}' | '\u{202f}' => {}
            '(' if digits.is_empty() => open = true,
            ')' if open => closed = true,
            '-' | '−' | '–' if digits.is_empty() || !digits.ends_with(['.', ',']) => {
                if negative {
                    return None;
                }
                negative = true;
                if !digits.is_empty() {
                    closed = true;
                }
            }
            '+' if digits.is_empty() => {}
            '%' | '$' | '€' | '£' | '¥' | '₹' | '¢' | '*' => {}
            _ if c.is_alphabetic() => letters.push(c),
            _ => return None,
        }
    }
    // Names of money that are not among the codes and signs.
    const MONEY: &[&str] = &[
        "", "rs", "kr", "rmb", "c", "ca", "au", "us", "n", "a", "s", "hk", "nz",
    ];
    let code = letters.to_uppercase();
    // C$ 107 is an amount, C107 is a code. K 25.50 is one of Zambia, K-1 and 25K are not.
    let named = match letters.as_str() {
        "c" | "ca" | "au" | "us" | "n" | "a" | "s" | "hk" | "nz" => body.contains('$'),
        "k" => {
            let rest = body.trim_start_matches(['(', '-', '−', ' ']);
            rest.starts_with("k ") || rest.starts_with('k') && rest.contains(['.', ','])
        }
        l => {
            MONEY.contains(&l)
                || CODES.contains(&code.as_str())
                || SIGNS.iter().any(|(sign, _)| sign.eq_ignore_ascii_case(l))
        }
    };
    if !named || (open && !closed) {
        return None;
    }
    let value = plain_number(digits.trim_end_matches(['.', ',']), comma)?;
    Some(if negative || open { -value } else { value })
}

fn plain_number(digits: &str, comma: bool) -> Option<f64> {
    if !digits.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let grouped = |s: &str, mark: char| {
        let mut parts = s.split(mark);
        let first = parts.next().unwrap_or("");
        let rest: Vec<&str> = parts.collect();
        // 1,00,000 is grouped as in India. 30.01.19 is a date.
        (1..=3).contains(&first.len())
            && rest.iter().all(|p| p.len() == 3 || p.len() == 2)
            && rest.last().is_some_and(|p| p.len() == 3)
    };
    let (dots, commas) = (digits.matches('.').count(), digits.matches(',').count());
    let decimal = match (dots, commas) {
        (0, 0) => None,
        (_, 0) if dots > 1 => grouped(digits, '.').then_some(None)?,
        (0, _) if commas > 1 => grouped(digits, ',').then_some(None)?,
        (1, 0) => {
            if comma && digits.rsplit('.').next().is_some_and(|t| t.len() == 3) {
                None
            } else {
                Some('.')
            }
        }
        (0, 1) => {
            let tail = digits.rsplit(',').next().map_or(0, str::len);
            if tail == 3 && !comma { None } else { Some(',') }
        }
        // Both marks: the last one is the decimal mark.
        _ => {
            if digits.rfind('.') > digits.rfind(',') {
                Some('.')
            } else {
                Some(',')
            }
        }
    };
    let clean: String = digits
        .chars()
        .filter_map(|c| match c {
            '.' | ',' if Some(c) == decimal => Some('.'),
            '.' | ',' => None,
            c => Some(c),
        })
        .collect();
    if clean.matches('.').count() > 1 {
        return None;
    }
    clean.parse().ok()
}

const MONTHS: [&[&str]; 12] = [
    &[
        "january", "jan", "januar", "jänner", "enero", "ene", "janvier", "janv", "gennaio", "gen",
        "janeiro",
    ],
    &[
        "february",
        "feb",
        "februar",
        "febrero",
        "février",
        "fevr",
        "févr",
        "febbraio",
        "fevereiro",
    ],
    &[
        "march", "mar", "märz", "maerz", "mrz", "marzo", "mars", "março",
    ],
    &["april", "apr", "abril", "abr", "avril", "avr", "aprile"],
    &["may", "mai", "mayo", "maggio", "mag", "maio"],
    &[
        "june", "jun", "juni", "junio", "juin", "giugno", "giu", "junho",
    ],
    &[
        "july", "jul", "juli", "julio", "juillet", "juil", "luglio", "lug", "julho",
    ],
    &["august", "aug", "agosto", "ago", "août", "aout"],
    &[
        "september",
        "sep",
        "sept",
        "septiembre",
        "septembre",
        "settembre",
        "set",
        "setembro",
    ],
    &[
        "october", "oct", "oktober", "okt", "octubre", "octobre", "ottobre", "ott", "outubro",
    ],
    &["november", "nov", "noviembre", "novembre", "novembro"],
    &[
        "december",
        "dec",
        "dezember",
        "dez",
        "diciembre",
        "dic",
        "décembre",
        "déc",
        "dicembre",
        "dezembro",
    ],
];

fn month(word: &str) -> Option<u32> {
    let w = word
        .trim_matches(|c: char| !c.is_alphabetic())
        .to_lowercase();
    MONTHS
        .iter()
        .position(|names| names.contains(&w.as_str()))
        .map(|i| i as u32 + 1)
}

/// A date without separators, 060107. Any other six figures look the same, so it
/// counts only where a date is asked for.
fn compact(printed: &str) -> Option<(u32, u32, u32, bool)> {
    let s = printed.trim();
    if !matches!(s.len(), 6 | 8) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |r: std::ops::Range<usize>| s[r].parse::<u32>().ok();
    let (m, d, y) = (part(0..2)?, part(2..4)?, part(4..s.len())?);
    let y = match y {
        0..70 => 2000 + y,
        70..100 => 1900 + y,
        _ => y,
    };
    ((1..=12).contains(&m) && (1..=31).contains(&d) && (1900..2100).contains(&y))
        .then_some((y, m, d, true))
}

/// Year, month and day of a printed date. The third part is true when the order
/// of day and month could not be told from the figures.
pub fn date(printed: &str, day_first: bool) -> Option<(u32, u32, u32, bool)> {
    let parts: Vec<&str> = printed
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | '-' | '.' | ',' | '–'))
        .map(|p| p.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|p| {
            !p.is_empty() && !["de", "of", "den", "del"].contains(&p.to_lowercase().as_str())
        })
        .collect();
    let number = |s: &str| -> Option<u32> {
        let d = s.trim_end_matches(|c: char| c.is_alphabetic());
        (s.len() - d.len() <= 2 && d.len() <= 4)
            .then(|| d.parse().ok())
            .flatten()
    };
    let year = |s: &str| -> Option<u32> {
        let n: u32 = s.parse().ok()?;
        match s.len() {
            4 if (1700..=2200).contains(&n) => Some(n),
            2 => Some(if n < 70 { 2000 + n } else { 1900 + n }),
            _ => None,
        }
    };
    let good = |y: u32, m: u32, d: u32, open: bool| {
        ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d, open))
    };
    match parts[..] {
        [a, b, c] => {
            if let Some(m) = month(a) {
                return good(year(c)?, m, number(b)?, false);
            }
            if let Some(m) = month(b) {
                return match a.len() {
                    4 => good(year(a)?, m, number(c)?, false),
                    _ => good(year(c)?, m, number(a)?, false),
                };
            }
            if a.len() == 4 {
                return good(year(a)?, number(b)?, number(c)?, false);
            }
            let (x, y) = (number(a)?, number(b)?);
            if a.len() > 2 || b.len() > 2 {
                return None;
            }
            match (x > 12, y > 12) {
                (true, false) => good(year(c)?, y, x, false),
                (false, true) => good(year(c)?, x, y, false),
                (true, true) => None,
                _ if day_first => good(year(c)?, y, x, x != y),
                _ => good(year(c)?, x, y, x != y),
            }
        }
        [one] if one.len() == 8 && one.bytes().all(|b| b.is_ascii_digit()) => {
            let y = one[..4].parse().ok().filter(|y| (1900..2100).contains(y))?;
            good(y, one[4..6].parse().ok()?, one[6..].parse().ok()?, false)
        }
        _ => None,
    }
}

pub fn ticked(printed: &str) -> Option<bool> {
    let w = printed.trim();
    match w {
        // OCR reads a crossed or an empty box as a character of the same shape.
        "☒" | "☑" | "✓" | "✔" | "✗" | "✘" | "■" | "⊠" | "[x]" | "[X]" | "区" | "図" =>
        {
            return Some(true);
        }
        "☐" | "□" | "[ ]" | "[]" | "❏" | "○" | "口" | "囗" => return Some(false),
        _ => {}
    }
    match w
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
        .as_str()
    {
        "yes" | "y" | "true" | "x" | "ja" | "oui" | "si" | "sí" => Some(true),
        "no" | "n" | "false" | "nein" | "non" => Some(false),
        _ => None,
    }
}

fn email(word: &str) -> bool {
    let w = bare(word);
    w.split_once('@')
        .is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.contains('@'))
}

fn coded(word: &str) -> bool {
    let w = bare(word);
    w.bytes().any(|b| b.is_ascii_digit()) && !w.contains('@')
}

/// Whether a word is a sign of money or of a negative amount that stands alone.
pub fn sign(word: &str) -> bool {
    let w = bare(word);
    let name = w.trim_matches(['(', '-', '−']);
    !w.is_empty()
        && (name.is_empty()
            || name == "K"
            || CODES.contains(&name)
            || SIGNS.iter().any(|(sign, _)| *sign == name))
}

/// Where the amount ends that begins at a word, with the signs around it.
fn counted(words: &[&str], tied: &[bool], from: usize, habits: &Habits) -> Option<usize> {
    let n = words.len();
    // Up to two signs may stand alone in front of it: - $ 500.00.
    let lead = words[from..].iter().take(2).take_while(|w| sign(w)).count();
    let first = from + lead;
    if first >= n || !words[first].bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let reads = |end: usize| {
        let print: Vec<&str> = words[from..end].iter().map(|w| bare(w)).collect();
        amount(&print.join(" "), habits.comma).is_some()
    };
    let mut end = first + 1;
    // A number set in boxes, one figure in each: 3 3 . 3 3.
    let figure = |w: &&&str| {
        w.len() == 1 && w.contains(|c: char| c.is_ascii_digit() || matches!(c, '.' | ','))
    };
    let boxed = words[first..].iter().take_while(figure).count();
    if boxed > 2 {
        end = first + boxed;
    }
    while end < n && tied.get(end) == Some(&true) {
        end += 1;
    }
    if tied.is_empty() && habits::grouped(&words[first..]) {
        end = n;
    }
    // A bracket, a sign or a unit may stand alone behind it.
    if end < n && matches!(bare(words[end]), "%" | ")" | "CR" | "-") {
        end += usize::from(reads(end + 1));
    }
    reads(end).then_some(end)
}

/// The first run of words in a region that reads as the wanted sort, with a fit
/// between 0 and 1.
///
/// `tied` says of every word whether it goes on with the number of the word before.
/// It is empty for the words of a cell.
pub fn find(
    sort: Sort,
    words: &[&str],
    tied: &[bool],
    habits: &Habits,
) -> Option<(Range<usize>, f32)> {
    let n = words.len();
    if n == 0 {
        return None;
    }
    match sort {
        Sort::Amount | Sort::Money => {
            let mut passed = 0;
            let mut i = 0;
            while i < n {
                let Some(end) = counted(words, tied, i, habits) else {
                    i += 1;
                    continue;
                };
                let rate = words[i..end].iter().any(|w| w.contains('%'));
                if rate && sort == Sort::Money {
                    passed += end - i;
                    i = end;
                    continue;
                }
                return Some((i..end, 1. - 0.08 * (i - passed).min(5) as f32));
            }
            None
        }
        Sort::Date => {
            for i in 0..n {
                for len in [1, 3, 2, 4, 5] {
                    if i + len <= n && date(&words[i..i + len].join(" "), false).is_some() {
                        return Some((i..i + len, 1. - 0.05 * i.min(6) as f32));
                    }
                }
            }
            if let Some(i) = (0..n).find(|&i| compact(words[i]).is_some()) {
                return Some((i..i + 1, 0.7));
            }
            // A month and a year, a quarter or a bare year is a weak date.
            (0..n)
                .find(|&i| {
                    month(words[i]).is_some()
                        && i + 1 < n
                        && words[i + 1].bytes().any(|b| b.is_ascii_digit())
                })
                .map(|i| (i..i + 2, 0.6))
        }
        Sort::Email => (0..n).find(|&i| email(words[i])).map(|i| (i..i + 1, 1.)),
        Sort::Phone => {
            let digit = |w: &str| w.bytes().filter(u8::is_ascii_digit).count();
            let part = |w: &str| {
                digit(w) > 0
                    && w.chars().all(|c| {
                        c.is_ascii_digit() || matches!(c, '(' | ')' | '-' | '+' | '.' | '/' | ',')
                    })
                    && date(w, false).is_none()
            };
            let start = (0..n).find(|&i| part(words[i]))?;
            let end = (start..n).find(|&i| !part(words[i])).unwrap_or(n);
            let count: usize = words[start..end].iter().map(|w| digit(w)).sum();
            (7..=15).contains(&count).then_some((start..end, 1.))
        }
        Sort::Code => {
            let Some(start) = (0..n).find(|&i| coded(words[i])) else {
                // Now and then a code is a word: MULTI, TBD, EXEMPT.
                let word = bare(words.first()?);
                let capital = word.len() >= 2 && word.chars().all(|c| c.is_ascii_uppercase());
                return (capital && n == 1).then_some((0..1, 0.45));
            };
            // Codes may be printed in groups: DE12 3456 7890, 12-34 567.
            let mut end = start + 1;
            while end < n && coded(words[end]) && end - start < 6 {
                end += 1;
            }
            Some((
                start..end,
                if start == 0 {
                    1.
                } else {
                    0.8 - 0.1 * start.min(5) as f32
                },
            ))
        }
        Sort::Mark => (0..n.min(3))
            .find(|&i| ticked(words[i]).is_some())
            .map(|i| (i..i + 1, 1.)),
        Sort::Text => {
            let letters = words.iter().any(|w| w.chars().any(char::is_alphanumeric));
            letters.then_some((
                0..n,
                if words.iter().any(|w| w.chars().any(char::is_alphabetic)) {
                    0.9
                } else {
                    0.7
                },
            ))
        }
    }
}

/// Whether a printed word is one of the two answers, and which.
pub fn answer(printed: &str) -> Option<bool> {
    match bare(printed).trim_matches('.').to_lowercase().as_str() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// Whether a field of plain text asks for a measure, which holds a digit:
/// depth_set, hole_size.
pub fn measured(field: &Field) -> bool {
    const MEASURES: &[&str] = &[
        "depth",
        "size",
        "weight",
        "length",
        "width",
        "height",
        "distance",
        "pressure",
        "volume",
        "percent",
        "percentage",
        "temperature",
        "quantity",
        "count",
        "miles",
        "acres",
        "area",
        "gravity",
        "mileage",
        "odometer",
        "year",
        "age",
        "diameter",
        "thickness",
        "zip",
        "phone",
        "max",
        "min",
        "maximum",
        "minimum",
        "ft",
        "feet",
        "psi",
        "bbl",
        "lbs",
        "pct",
        "days",
        "hours",
    ];
    let words = text::tokens(&field.name);
    matches!(field.kind, Kind::Text)
        && (words.last().is_some_and(|w| MEASURES.contains(&w.as_str()))
            || matches!(&words[..], [w, end] if end == "set" && MEASURES.contains(&w.as_str())))
}

/// Whether some print can be a measure: it holds a digit or says that there is none.
pub fn measure(printed: &str) -> bool {
    let words = [
        "n/a", "na", "none", "tbd", "unknown", "nil", "various", "surface",
    ];
    printed.chars().any(|c| c.is_ascii_digit())
        || words.contains(&printed.trim().to_lowercase().as_str())
}

/// The option of a closed list that the printed words name.
pub fn option(options: &[String], printed: &str) -> Option<(usize, f32)> {
    let said = text::tokens(printed);
    if said.is_empty() {
        return None;
    }
    let squeezed: String = said.concat();
    let mut best: Option<(usize, f32)> = None;
    for (i, name) in options.iter().enumerate() {
        let want = text::tokens(name);
        if want.is_empty() {
            continue;
        }
        let score = if want == said || want.concat() == squeezed {
            1.
        } else {
            let like = |w: &String| said.iter().map(|s| text::alike(w, s)).fold(0., f32::max);
            let hit: f32 = want.iter().map(like).sum();
            // Rate/mile says per mile without the word per.
            let weight = |w: &String| if text::light(w) { 0.1 } else { 1. };
            let whole: f32 = want.iter().map(weight).sum();
            let cover = want.iter().map(|w| weight(w) * like(w)).sum::<f32>() / whole;
            let clean = hit / said.len().max(want.len()) as f32;
            0.6 * cover + 0.4 * clean - 0.1
        };
        if score >= 0.6 && best.is_none_or(|(_, b)| score > b) {
            best = Some((i, score));
        }
    }
    best
}

/// Turn printed words into the value the schema asks for. None when they do not
/// read as that type: a printed value is never bent into one.
pub fn meaning(field: &Field, printed: &str, habits: &Habits) -> Option<Value> {
    let printed = printed.trim();
    if printed.is_empty() {
        return None;
    }
    match &field.kind {
        Kind::Number | Kind::Integer => {
            let n = amount(printed, habits.comma)?;
            if n.fract() == 0.
                && n.abs() < 9e15
                && (matches!(field.kind, Kind::Integer) || !printed.contains(['.', ',']))
            {
                return Some(json!(n as i64));
            }
            matches!(field.kind, Kind::Number)
                .then(|| Number::from_f64(n).map(Value::Number))
                .flatten()
        }
        Kind::Boolean => ticked(printed).map(Value::Bool),
        Kind::Date => {
            let (y, m, d, _) = date(printed, habits.day_first).or_else(|| compact(printed))?;
            Some(json!(format!("{y:04}-{m:02}-{d:02}")))
        }
        Kind::Choice(options) => option(options, printed).map(|(i, _)| json!(options[i])),
        Kind::Text => Some(json!(printed)),
        Kind::Object(_) | Kind::List(_) => None,
    }
}
