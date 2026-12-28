//! What a document says of itself without a caption: who sent it, in the
//! letterhead; its currency, by the codes and signs at its amounts; and what it
//! is, in its title.
use super::{
    Field, Kind,
    sheet::{Sheet, bottom, right},
    text, value,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq)]
pub enum Ask {
    Sender,
    Currency,
    Sort,
}

/// A value with the words that say it.
pub struct Said {
    pub sheet: usize,
    pub words: Vec<usize>,
    /// Given in place of the print: the code of a currency, an option.
    pub meaning: Option<String>,
    pub sure: f32,
}

fn any(text: &str, words: &[&str]) -> bool {
    words.contains(&text.to_lowercase().as_str())
}

pub fn asks(field: &Field) -> Option<Ask> {
    let name = field.name.replace(['_', '-', '.'], " ").to_lowercase();
    let words: Vec<&str> = name.split_whitespace().collect();
    const SENDERS: &[&str] = &[
        "vendor",
        "supplier",
        "seller",
        "merchant",
        "store",
        "issuer",
        "restaurant",
        "retailer",
        "shop",
        "biller",
        "sender",
    ];
    match words[..] {
        [.., "currency"] | [.., "currency", "code"] => Some(Ask::Currency),
        [.., "document" | "doc", "type" | "kind"] => Some(Ask::Sort),
        ["company"] | ["company", "name"] => Some(Ask::Sender),
        [w] | [w, "name"] if SENDERS.contains(&w) => Some(Ask::Sender),
        _ => None,
    }
}

const CODES: &[&str] = &[
    "USD", "EUR", "GBP", "CAD", "AUD", "NZD", "CHF", "JPY", "CNY", "INR", "ZAR", "NAD", "BWP",
    "ZMW", "KES", "NGN", "GHS", "EGP", "MAD", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF", "RON",
    "TRY", "ILS", "AED", "SAR", "SGD", "HKD", "MYR", "THB", "IDR", "PHP", "VND", "KRW", "TWD",
    "BRL", "MXN", "ARS", "CLP", "COP", "PEN", "RUB", "UAH", "PKR", "BDT", "LKR",
];

/// Signs before or after an amount. The longer sign counts first: N$ is no $.
const SIGNS: &[(&str, &str)] = &[
    ("US$", "USD"),
    ("CA$", "CAD"),
    ("AU$", "AUD"),
    ("NZ$", "NZD"),
    ("HK$", "HKD"),
    ("MX$", "MXN"),
    ("NT$", "TWD"),
    ("C$", "CAD"),
    ("A$", "AUD"),
    ("S$", "SGD"),
    ("N$", "NAD"),
    ("R$", "BRL"),
    ("€", "EUR"),
    ("£", "GBP"),
    ("¥", "JPY"),
    ("₹", "INR"),
    ("₩", "KRW"),
    ("₽", "RUB"),
    ("₺", "TRY"),
    ("₦", "NGN"),
    ("₱", "PHP"),
    ("₪", "ILS"),
    ("฿", "THB"),
    ("zł", "PLN"),
    ("Rs.", "INR"),
    ("Rs", "INR"),
    ("KSh", "KES"),
    ("RM", "MYR"),
    ("R", "ZAR"),
    ("$", "USD"),
];

/// Countries whose own money is written with the plain dollar sign.
const DOLLARS: &[(&str, &str)] = &[
    ("canada", "CAD"),
    ("australia", "AUD"),
    ("zealand", "NZD"),
    ("singapore", "SGD"),
    ("namibia", "NAD"),
    ("kong", "HKD"),
    ("mexico", "MXN"),
];

fn currency(sheets: &[Sheet]) -> Option<Said> {
    let mut all: BTreeMap<&str, (f32, usize, usize, bool)> = BTreeMap::new();
    let mut country = None;
    let digit =
        |s: &str| s.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '(' | '-' | '−'));
    for (s, sheet) in sheets.iter().enumerate() {
        for (w, word) in sheet.words.iter().enumerate() {
            let print = word
                .text
                .trim_matches(['(', ')', ',', ':', ';', '-', '−', '[', ']']);
            let mut count = |code: &'static str, much: f32, named: bool| {
                let slot = all.entry(code).or_insert((0., s, w, named));
                slot.0 += much;
                if named && !slot.3 {
                    *slot = (slot.0, s, w, true);
                }
            };
            if let Some(code) = CODES.iter().find(|c| **c == print) {
                count(code, 4., true);
                continue;
            }
            if country.is_none() {
                let place = print.trim_end_matches('.').to_lowercase();
                country = DOLLARS.iter().find(|d| d.0 == place).map(|d| d.1);
            }
            let next = sheet.words.get(w + 1).filter(|n| n.segment == word.segment);
            let sign = SIGNS.iter().find(|(sign, _)| {
                print.strip_prefix(sign).is_some_and(|rest| {
                    digit(rest) || rest.is_empty() && next.is_some_and(|n| digit(&n.text))
                }) || (sign.chars().all(|c| !c.is_ascii_alphabetic())
                    && print.strip_suffix(sign).is_some_and(digit))
            });
            if let Some((_, code)) = sign {
                count(code, 1., false);
            }
        }
    }
    // The plain sign is that of the dollar the document names.
    let plain = all.get("USD").filter(|u| !u.3).copied();
    if let Some(dollars) = plain {
        let named = ["CAD", "AUD", "NZD", "SGD", "NAD", "HKD", "MXN"]
            .into_iter()
            .find(|c| all.contains_key(c));
        if let Some(code) = named.or(country) {
            all.remove("USD");
            let slot = all.entry(code).or_insert(dollars);
            slot.0 = slot.0.max(dollars.0) + 1.;
        }
    }
    let mut order: Vec<_> = all.into_iter().collect();
    order.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    let (code, (much, sheet, word, named)) = *order.first()?;
    let rival = order.get(1).map_or(0., |o| o.1.0);
    let sure = if rival * 2. > much {
        0.5
    } else if named {
        0.9
    } else if code == "USD" {
        0.75
    } else {
        0.85
    };
    Some(Said {
        sheet,
        words: vec![word],
        meaning: Some(code.to_owned()),
        sure,
    })
}

/// Words that say what a paper is, or that it is a copy, and not whose it is.
/// What the last word of a title says when the title names the document.
const KINDS: &[&str] = &[
    "sheet",
    "list",
    "schedule",
    "rates",
    "guide",
    "catalog",
    "catalogue",
    "brochure",
    "summary",
    "notice",
    "policy",
    "manual",
];

const NOUNS: &[&str] = &[
    "invoice",
    "tax",
    "receipt",
    "statement",
    "credit",
    "debit",
    "note",
    "memo",
    "bill",
    "quote",
    "quotation",
    "order",
    "purchase",
    "sales",
    "delivery",
    "packing",
    "slip",
    "report",
    "form",
    "copy",
    "original",
    "duplicate",
    "page",
    "of",
    "the",
    "and",
    "date",
    "number",
    "no",
    "account",
    "proforma",
    "pro",
    "forma",
    "commercial",
    "customer",
    "certificate",
    "application",
    "permit",
    "agreement",
    "contract",
    "welcome",
    "to",
    "thank",
    "you",
    "for",
    "your",
    "reprint",
    "draft",
    "void",
    "paid",
    "guest",
    "check",
    "table",
    "server",
    "cashier",
    "remittance",
    "advice",
];

fn sort(field: &Field, sheets: &[Sheet]) -> Option<Said> {
    let sheet = sheets.first()?;
    let end = sheet
        .words
        .iter()
        .map(|w| bottom(&w.bbox))
        .fold(0., f32::max);
    let mut lines: Vec<&super::sheet::Segment> = sheet
        .segments
        .iter()
        .filter(|s| s.bbox.y < 0.45 * end && s.words.len() <= 6)
        .collect();
    lines.sort_by(|a, b| {
        b.size
            .total_cmp(&a.size)
            .then(a.bbox.y.total_cmp(&b.bbox.y))
    });
    let read = |s: &super::sheet::Segment| {
        let words: Vec<&str> = sheet.words[s.words.clone()]
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        words.join(" ")
    };
    for line in lines {
        let print = read(line);
        let kind = print
            .split_whitespace()
            .any(|w| any(w.trim_matches(['.', ':']), &NOUNS[..19]));
        let meaning = match &field.kind {
            Kind::Choice(options) => match value::option(options, &print) {
                Some((i, fit)) if fit >= 0.75 => Some(options[i].clone()),
                _ => continue,
            },
            _ if kind && !sheet.words[line.words.clone()].iter().any(|w| w.colon) => None,
            _ => continue,
        };
        return Some(Said {
            sheet: 0,
            words: line.words.clone().collect(),
            meaning,
            sure: 0.75,
        });
    }
    None
}

fn sender(sheets: &[Sheet]) -> Option<Said> {
    const FORMS: &[&str] = &[
        "inc",
        "llc",
        "ltd",
        "limited",
        "corp",
        "corporation",
        "co",
        "company",
        "gmbh",
        "plc",
        "llp",
        "lp",
        "sa",
        "ag",
        "bv",
        "pty",
        "sarl",
        "srl",
        "oy",
        "ab",
        "as",
        "nv",
        "cc",
        "kg",
        "spa",
    ];
    const OTHERS: &[&str] = &[
        "bill",
        "billed",
        "ship",
        "shipped",
        "sold",
        "deliver",
        "delivered",
        "customer",
        "client",
        "consignee",
        "attention",
        "attn",
        "buyer",
        "recipient",
    ];
    let sheet = sheets.first()?;
    let end = sheet
        .words
        .iter()
        .map(|w| bottom(&w.bbox))
        .fold(0., f32::max);
    let mut sizes: Vec<f32> = sheet.words.iter().map(|w| w.size).collect();
    sizes.sort_by(f32::total_cmp);
    let usual = sizes.get(sizes.len() / 2)?.max(1.);
    // The names in web and mail addresses.
    let sites: Vec<String> = sheets
        .iter()
        .flat_map(|s| &s.words)
        .filter_map(|w| {
            let t = w.text.to_lowercase();
            let t = t
                .trim_start_matches("https://")
                .trim_start_matches("http://");
            let site = t
                .split_once('@')
                .map(|a| a.1)
                .or_else(|| t.strip_prefix("www."))?;
            Some(site.split('.').next()?.replace('-', ""))
        })
        .collect();
    let tells = |s: &super::sheet::Segment| {
        let words = &sheet.words[s.words.clone()];
        let digits = |w: &super::sheet::Word| w.text.bytes().any(|b| b.is_ascii_digit());
        words
            .iter()
            .any(|w| w.text.contains('@') || w.text.to_lowercase().starts_with("www."))
            || words.iter().any(digits)
                && words
                    .iter()
                    .any(|w| w.text.chars().any(char::is_alphabetic))
    };
    // Rates effective January 2, 2024 says when, and not who.
    let year = |w: &str| w.len() == 4 && w.parse::<u32>().is_ok_and(|y| (1900..2100).contains(&y));
    let mut best: Vec<(f32, usize)> = Vec::new();
    for (i, s) in sheet.segments.iter().enumerate() {
        let words = &sheet.words[s.words.clone()];
        let clean = |w: &super::sheet::Word| {
            w.text
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        };
        let letters = words.iter().flat_map(|w| w.text.chars());
        let (alphabetic, all) = letters.fold((0, 0), |(a, n), c| {
            (
                a + usize::from(c.is_alphabetic()),
                n + usize::from(c.is_alphanumeric()),
            )
        });
        if s.bbox.y > 0.4 * end
            || words.len() > 9
            || alphabetic < 3
            || alphabetic * 10 < all * 7
            || words.iter().any(|w| w.colon || w.text.contains('@'))
            || words.iter().map(clean).any(|w| year(&w))
            || words
                .iter()
                .map(clean)
                .all(|w| w.is_empty() || any(&w, NOUNS))
            || words.first().is_some_and(|w| any(&clean(w), OTHERS))
        {
            continue;
        }
        let aligned = |o: &super::sheet::Segment| {
            let middle = |b: &crate::layout::Rect| b.x + b.w / 2.;
            (o.bbox.x - s.bbox.x).abs() < usual
                || (right(&o.bbox) - right(&s.bbox)).abs() < usual
                || (middle(&o.bbox) - middle(&s.bbox)).abs() < 1.5 * usual
        };
        let near = |range: std::ops::Range<usize>| {
            sheet.lines[range]
                .iter()
                .flat_map(|l| &sheet.segments[l.clone()])
                .filter(|o| aligned(o))
        };
        // Under a caption that asks for the other party, it is the other party.
        let theirs = near(s.line.saturating_sub(4)..s.line).any(|o| {
            let first = sheet.words[o.words.clone()].iter().take(2);
            first.map(clean).any(|w| any(&w, OTHERS))
        });
        let below = near(s.line + 1..(s.line + 5).min(sheet.lines.len()))
            .filter(|o| tells(o))
            .count();
        let form = words.len() > 1 && words[1..].iter().map(clean).any(|w| any(&w, FORMS));
        let named = words
            .iter()
            .map(clean)
            .any(|w| w.len() >= 4 && sites.iter().any(|site| site.contains(&w)));
        // Car Pool Rate Sheet names the document.
        let titled = words.iter().map(clean).next_back();
        let titled = titled.is_some_and(|w| any(&w, NOUNS) || any(&w, KINDS));
        let flag = |b: bool, much: f32| if b { much } else { 0. };
        let score = 1.2 * (s.size / usual - 1.).clamp(0., 1.)
            + flag(form, 1.)
            + flag(s.line == 0, 0.6)
            + flag(s.line < 4, 0.3)
            + flag(words.iter().all(|w| w.bold), 0.4)
            + flag(below >= 1, 0.5)
            + flag(below >= 2, 0.2)
            + flag(named, 0.8)
            - flag(theirs, 2.)
            - flag(titled && !form && !named, 1.);
        best.push((score, i));
    }
    best.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let &(score, at) = best.first()?;
    let rival = best.get(1).map_or(0., |b| b.0);
    if score < 1.1 {
        return None;
    }
    Some(Said {
        sheet: 0,
        words: sheet.segments[at].words.clone().collect(),
        meaning: None,
        sure: (0.5 + 0.12 * (score - 1.1) + 0.15 * (score - rival)).min(0.9),
    })
}

pub fn read(ask: Ask, field: &Field, sheets: &[Sheet]) -> Option<Said> {
    match ask {
        Ask::Sender => sender(sheets),
        Ask::Currency => {
            let mut said = currency(sheets)?;
            if let Kind::Choice(options) = &field.kind {
                let code = said.meaning.take()?;
                let print = &sheets[said.sheet].words[said.words[0]].text;
                let sign: String = print.chars().filter(|c| !c.is_ascii_digit()).collect();
                let same = |o: &&String| {
                    o.eq_ignore_ascii_case(&code)
                        || text::tokens(o).concat() == code.to_lowercase()
                        || **o == sign
                };
                said.meaning = Some(options.iter().find(same)?.clone());
            }
            Some(said)
        }
        Ask::Sort => sort(field, sheets),
    }
}
