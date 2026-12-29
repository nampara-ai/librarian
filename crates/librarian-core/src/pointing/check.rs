//! Numbers that prove themselves: the check digits of tax numbers, accounts,
//! articles, papers of value, firms and vehicles. A check says whether a number was
//! read as it was issued. It changes no number.
use super::text;

/// A weighted sum of the figures before the check digit.
struct Rule {
    country: &'static str,
    length: usize,
    weights: &'static [u32],
    modulus: u32,
    /// The check digit is what is missing to the modulus, or else the rest itself.
    missing: bool,
    /// What stands for ten and eleven. Without it no such number is issued.
    ten: Option<u32>,
}

#[rustfmt::skip]
const RULES: &[Rule] = &[
    Rule { country: "PT", length: 9, weights: &[9, 8, 7, 6, 5, 4, 3, 2], modulus: 11, missing: true, ten: Some(0) },
    Rule { country: "NL", length: 9, weights: &[9, 8, 7, 6, 5, 4, 3, 2], modulus: 11, missing: false, ten: None },
    Rule { country: "CH", length: 9, weights: &[5, 4, 3, 2, 7, 6, 5, 4], modulus: 11, missing: true, ten: None },
    Rule { country: "PL", length: 10, weights: &[6, 5, 7, 2, 3, 4, 5, 6, 7], modulus: 11, missing: false, ten: None },
    Rule { country: "DK", length: 8, weights: &[2, 7, 6, 5, 4, 3, 2], modulus: 11, missing: true, ten: None },
    Rule { country: "NO", length: 9, weights: &[3, 2, 7, 6, 5, 4, 3, 2], modulus: 11, missing: true, ten: None },
    Rule { country: "FI", length: 8, weights: &[7, 9, 10, 5, 8, 4, 2], modulus: 11, missing: true, ten: None },
    Rule { country: "GR", length: 9, weights: &[256, 128, 64, 32, 16, 8, 4, 2], modulus: 11, missing: false, ten: Some(0) },
];

fn figures(s: &str) -> Vec<u32> {
    s.chars().filter_map(|c| c.to_digit(10)).collect()
}

fn holds(rule: &Rule, d: &[u32]) -> bool {
    let Some((check, body)) = d.split_last().filter(|_| d.len() == rule.length) else {
        return false;
    };
    let sum: u32 = body.iter().zip(rule.weights).map(|(a, b)| a * b).sum();
    let rest = sum % rule.modulus;
    let want = if rule.missing && rest > 0 {
        rule.modulus - rest
    } else {
        rest
    };
    match want {
        0..=9 => want == *check,
        _ => rule.ten == Some(*check),
    }
}

/// Every second figure from the right counts twice.
fn luhn(d: &[u32]) -> bool {
    let sum: u32 = d
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &x)| {
            if i % 2 == 0 {
                x
            } else {
                x * 2 / 10 + x * 2 % 10
            }
        })
        .sum();
    d.len() > 1 && sum.is_multiple_of(10)
}

/// Figures and letters, A as 10, as one long number: its rest by 97.
fn rest97(s: &str) -> u32 {
    s.chars().filter_map(|c| c.to_digit(36)).fold(0, |rest, v| {
        if v < 10 {
            (rest * 10 + v) % 97
        } else {
            (rest * 100 + v) % 97
        }
    })
}

fn clean(print: &str) -> String {
    let kept = print.chars().filter(char::is_ascii_alphanumeric);
    kept.collect::<String>().to_ascii_uppercase()
}

fn german(d: &[u32]) -> bool {
    let product = d[..8].iter().fold(10, |p, x| {
        let sum = (x + p) % 10;
        let sum = if sum == 0 { 10 } else { sum };
        2 * sum % 11
    });
    (11 - product) % 10 == d[8]
}

fn spanish(s: &str) -> bool {
    const LETTERS: &[u8] = b"TRWAGMYFPDXBNJZSQVHLCKE";
    let b = s.as_bytes();
    if b.len() != 9 || !b[1..8].iter().all(u8::is_ascii_digit) {
        return false;
    }
    // A person: figures and a letter, or a foreigner with X, Y or Z in front.
    let lead = match b[0] {
        b'X' => Some(0),
        b'Y' => Some(1),
        b'Z' => Some(2),
        c if c.is_ascii_digit() => Some(u32::from(c - b'0')),
        _ => None,
    };
    if let Some(lead) = lead {
        let n = s[1..8].parse::<u32>().unwrap_or(0) + lead * 10_000_000;
        return b[8] == LETTERS[(n % 23) as usize];
    }
    // A firm: a letter, seven figures and a figure or a letter.
    let d = figures(&s[1..8]);
    let sum: u32 = d
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            if i % 2 == 0 {
                x * 2 / 10 + x * 2 % 10
            } else {
                x
            }
        })
        .sum();
    let check = (10 - sum % 10) % 10;
    b[8] == b'0' + check as u8 || b[8] == b"JABCDEFGHI"[check as usize]
}

/// The countries whose tax numbers are built like this one.
fn taxpayer(print: &str) -> Vec<&'static str> {
    let all = clean(print);
    let letters = all.chars().take_while(char::is_ascii_alphabetic).count();
    // EL is Greece on tax numbers. A German number starts with DE.
    let (country, s) = match all.get(..2) {
        Some("CH") if all.starts_with("CHE") => (Some("CH"), &all[3..]),
        Some(c) if letters >= 2 && all.len() > 7 => {
            (Some(if c == "EL" { "GR" } else { c }), &all[2..])
        }
        _ => (None, all.as_str()),
    };
    let d = figures(s);
    let plain = d.len() == s.len() && d.iter().any(|x| *x != d[0]);
    let mut out: Vec<&'static str> = Vec::new();
    if plain {
        out.extend(RULES.iter().filter(|r| holds(r, &d)).map(|r| r.country));
        let two = |i: usize| d[i] * 10 + d[i + 1];
        let mut add = |country: &'static str, good: bool| {
            if good {
                out.push(country);
            }
        };
        match d.len() {
            9 => {
                add("FR", luhn(&d));
                add("DE", d[0] > 0 && german(&d));
                let sum: u32 = d[..7].iter().zip((2..=8).rev()).map(|(a, b)| a * b).sum();
                let sum = sum + two(7);
                add(
                    "GB",
                    sum.is_multiple_of(97) || (sum + 55).is_multiple_of(97),
                );
            }
            10 => {
                let first = d[..8].iter().fold(0, |n, x| n * 10 + x);
                add("BE", d[0] < 2 && 97 - first % 97 == two(8));
            }
            11 => {
                add("IT", luhn(&d));
                // The key of a French number, before the number of the firm.
                let firm = d[2..].iter().fold(0, |n, x| n * 10 + x);
                add("FR", luhn(&d[2..]) && (12 + 3 * (firm % 97)) % 97 == two(0));
                let weights = [10, 1, 3, 5, 7, 9, 11, 13, 15, 17, 19];
                let sum = d[0].checked_sub(1).map(|lead| {
                    let rest = d[1..].iter().zip(&weights[1..]).map(|(a, b)| a * b);
                    lead * 10 + rest.sum::<u32>()
                });
                add("AU", sum.is_some_and(|s| s % 89 == 0));
            }
            14 => {
                add("FR", luhn(&d));
                let check = |n: usize| {
                    let sum: u32 = (0..n).map(|i| d[i] * ((n - 1 - i) % 8 + 2) as u32).sum();
                    if sum % 11 < 2 { 0 } else { 11 - sum % 11 }
                };
                add("BR", check(12) == d[12] && check(13) == d[13]);
            }
            _ => {}
        }
    } else {
        if spanish(s) {
            out.push("ES");
        }
        // Nine figures, a B and two more.
        if let Some((front, back)) = s.split_once('B')
            && front.len() == 9
            && back.len() == 2
            && (RULES
                .iter()
                .any(|r| r.country == "NL" && holds(r, &figures(front)))
                || rest97(&format!("NL{s}")) == 1)
        {
            out.push("NL");
        }
    }
    if let Some(country) = country {
        out.retain(|c| *c == country);
    }
    out
}

fn iban(print: &str) -> bool {
    let s = clean(print);
    let front = s.bytes().take(2).all(|b| b.is_ascii_alphabetic());
    (15..=34).contains(&s.len()) && front && rest97(&format!("{}{}", &s[4..], &s[..4])) == 1
}

fn vehicle(print: &str) -> bool {
    const WEIGHTS: [u32; 17] = [8, 7, 6, 5, 4, 3, 2, 10, 0, 9, 8, 7, 6, 5, 4, 3, 2];
    let s = clean(print);
    let worth = |c: char| match c {
        '0'..='9' => c.to_digit(10),
        'A'..='H' => Some(c as u32 - 'A' as u32 + 1),
        'J'..='N' => Some(c as u32 - 'J' as u32 + 1),
        'P' => Some(7),
        'R' => Some(9),
        'S'..='Z' => Some(c as u32 - 'S' as u32 + 2),
        _ => None,
    };
    let Some(all) = s.chars().map(worth).collect::<Option<Vec<u32>>>() else {
        return false;
    };
    let sum: u32 = all.iter().zip(WEIGHTS).map(|(a, b)| a * b).sum();
    all.len() == 17 && s.as_bytes()[8] == b"0123456789X"[(sum % 11) as usize]
}

/// A security in the United States: nine places, every second counts twice.
fn cusip(s: &str) -> bool {
    let sum: u32 = s
        .chars()
        .take(8)
        .enumerate()
        .filter_map(|(i, c)| c.to_digit(36).map(|v| v * (1 + i as u32 % 2)))
        .map(|v| v / 10 + v % 10)
        .sum();
    s.len() == 9 && s[8..].parse::<u32>().ok() == Some((10 - sum % 10) % 10)
}

/// Whether the number that a field asks for is one that can be, or none when its
/// kind has no check digit or none is known here.
pub fn verdict(name: &str, print: &str) -> Option<bool> {
    let words = text::tokens(name);
    let has = |w: &str| words.iter().any(|t| t == w);
    let s = clean(print);
    let d = figures(&s);
    let plain = d.len() == s.len();
    if has("iban") {
        (s.len() >= 15).then(|| iban(print))
    } else if has("vin") {
        // Vehicles made for other markets than the American have no check digit.
        (s.len() == 17 && matches!(s.as_bytes()[0], b'1'..=b'5' | b'7')).then(|| vehicle(print))
    } else if has("lei") {
        (s.len() == 20).then(|| rest97(&s) == 1)
    } else if has("isin") {
        let spelled: String = s
            .chars()
            .filter_map(|c| c.to_digit(36))
            .map(|v| v.to_string())
            .collect();
        (s.len() == 12).then(|| luhn(&figures(&spelled)))
    } else if has("cusip") {
        (s.len() == 9).then(|| cusip(&s))
    } else if has("npi") {
        (plain && d.len() == 10).then(|| luhn(&figures(&format!("80840{s}"))))
    } else if has("routing") || has("aba") {
        (plain && d.len() == 9).then(|| {
            let sum: u32 = d
                .iter()
                .zip([3, 7, 1].iter().cycle())
                .map(|(a, b)| a * b)
                .sum();
            sum.is_multiple_of(10)
        })
    } else if has("gtin") || has("ean") || has("upc") {
        (plain && matches!(d.len(), 8 | 12..=14)).then(|| {
            let back = d.iter().rev().enumerate();
            back.map(|(i, x)| if i % 2 == 0 { *x } else { 3 * x })
                .sum::<u32>()
                % 10
                == 0
        })
    } else {
        None
    }
}

/// The countries that call the number of a taxpayer by this word.
fn home(word: &str) -> &'static [&'static str] {
    match word {
        "nif" => &["PT", "ES"],
        "nipc" | "contribuinte" | "contrib" => &["PT"],
        "cif" => &["ES"],
        "cnpj" => &["BR"],
        "abn" => &["AU"],
        "siret" | "siren" => &["FR"],
        "ustid" | "ustidnr" => &["DE"],
        "piva" | "partitaiva" => &["IT"],
        "nip" => &["PL"],
        "cvr" => &["DK"],
        "orgnr" => &["NO"],
        _ => &[],
    }
}

/// Whether a tax number is one that its country can have issued. Only a caption or a
/// prefix that names the country lets a number fail: many have no check digit, that
/// of an employer in the United States among them.
pub fn issued(word: &str, print: &str) -> Option<bool> {
    let all = clean(print);
    let passed = taxpayer(print);
    let known = home(word);
    let prefixed = |c: &&str| all.starts_with(*c) || *c == "GR" && all.starts_with("EL");
    const CHECKED: &[&str] = &[
        "PT", "ES", "FR", "DE", "IT", "NL", "BE", "PL", "GB", "DK", "FI", "GR",
    ];
    if passed.iter().any(|c| known.is_empty() || known.contains(c)) {
        Some(true)
    } else if !known.is_empty() || CHECKED.iter().any(prefixed) && figures(print).len() >= 8 {
        Some(false)
    } else {
        None
    }
}
