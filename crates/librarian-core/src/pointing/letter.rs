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
    /// The one the paper is addressed to.
    Recipient,
    Currency,
    Sort,
    /// The date of the paper itself.
    Day,
    /// The tax number, of the buyer or of the sender.
    Taxed(bool),
    /// Where the sender has his premises.
    Premises,
    /// The amount to pay.
    Total,
    /// The tax in it.
    Tax,
    /// The number of the paper itself.
    Number,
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
    const RECIPIENTS: &[&str] = &["customer", "client", "buyer", "purchaser", "recipient"];
    const PAPERS: &[&str] = &[
        "invoice",
        "issue",
        "receipt",
        "document",
        "transaction",
        "purchase",
        "sale",
        "bill",
        "billing",
        "paper",
        "letter",
    ];
    if matches!(field.kind, Kind::Text)
        && let Some(buyer) = super::plain::taxpayer(&field.name)
    {
        return Some(Ask::Taxed(buyer));
    }
    if super::sums::total(&field.name) && matches!(field.kind, Kind::Number) {
        return Some(Ask::Total);
    }
    if super::sums::tax(&field.name) && matches!(field.kind, Kind::Number) {
        return Some(Ask::Tax);
    }
    match words[..] {
        ["number"]
        | [
            "invoice" | "receipt" | "document" | "bill",
            "number" | "identifier",
        ] => Some(Ask::Number),
        ["date"]
        | ["date", "issued"]
        | ["date", "of", "issue" | "purchase" | "sale" | "invoice"] => Some(Ask::Day),
        [w, "date"] if PAPERS.contains(&w) => Some(Ask::Day),
        ["address"] => Some(Ask::Premises),
        [w, "address"] if SENDERS.contains(&w) || w == "company" => Some(Ask::Premises),
        [w] | [w, "name"] if RECIPIENTS.contains(&w) => Some(Ask::Recipient),
        ["bill" | "billed" | "sold", "to"] | ["bill" | "billed" | "sold", "to", "name"] => {
            Some(Ask::Recipient)
        }
        [.., "currency"] | [.., "currency", "code"] => Some(Ask::Currency),
        [.., "document" | "doc", "type" | "kind"] => Some(Ask::Sort),
        ["company"] | ["company", "name"] => Some(Ask::Sender),
        [w] | [w, "name"] if SENDERS.contains(&w) => Some(Ask::Sender),
        _ => None,
    }
}

pub const CODES: &[&str] = &[
    "USD", "EUR", "GBP", "CAD", "AUD", "NZD", "CHF", "JPY", "CNY", "INR", "ZAR", "NAD", "BWP",
    "ZMW", "KES", "NGN", "GHS", "EGP", "MAD", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF", "RON",
    "TRY", "ILS", "AED", "SAR", "SGD", "HKD", "MYR", "THB", "IDR", "PHP", "VND", "KRW", "TWD",
    "BRL", "MXN", "ARS", "CLP", "COP", "PEN", "RUB", "UAH", "PKR", "BDT", "LKR",
];

/// Signs before or after an amount. The longer sign counts first: N$ is no $.
pub const SIGNS: &[(&str, &str)] = &[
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
    ("Kč", "CZK"),
    ("Ft", "HUF"),
    ("฿", "THB"),
    ("zł", "PLN"),
    ("Rs.", "INR"),
    ("Rs", "INR"),
    ("KSh", "KES"),
    ("RM", "MYR"),
    ("R", "ZAR"),
    ("$", "USD"),
];

/// Signs that several countries use, and the country that a paper names: by its
/// name, by the code of its telephone numbers, or by the end of its addresses.
const SHARED: &[(&str, &str, &str, &str, &str)] = &[
    ("$", "canada", "", ".ca", "CAD"),
    ("$", "australia", "+61", ".au", "AUD"),
    ("$", "zealand", "+64", ".nz", "NZD"),
    ("$", "singapore", "+65", ".sg", "SGD"),
    ("$", "namibia", "+264", ".na", "NAD"),
    ("$", "kong", "+852", ".hk", "HKD"),
    ("$", "mexico", "+52", ".mx", "MXN"),
    ("K", "zambia", "+260", ".zm", "ZMW"),
    ("K", "papua", "+675", ".pg", "PGK"),
    ("kr", "sweden", "+46", ".se", "SEK"),
    ("kr", "sverige", "+46", ".se", "SEK"),
    ("kr", "norway", "+47", ".no", "NOK"),
    ("kr", "norge", "+47", ".no", "NOK"),
    ("kr", "denmark", "+45", ".dk", "DKK"),
    ("kr", "danmark", "+45", ".dk", "DKK"),
    ("Rs", "pakistan", "+92", ".pk", "PKR"),
    ("Rs", "lanka", "+94", ".lk", "LKR"),
    ("¥", "china", "+86", ".cn", "CNY"),
];

/// The code of a sign in a paper of a certain country.
fn local(sign: &str, sheets: &[Sheet]) -> Option<&'static str> {
    let own = |s: &str| {
        s.trim_end_matches('.')
            .eq_ignore_ascii_case(sign.trim_end_matches('.'))
    };
    let rows: Vec<_> = SHARED.iter().filter(|r| own(r.0)).collect();
    let words = sheets.iter().flat_map(|s| &s.words);
    words.into_iter().find_map(|w| {
        let print = w
            .text
            .trim_matches(['(', ')', ',', ';', '.', ':'])
            .to_lowercase();
        let named = |r: &&&(&str, &str, &str, &str, &'static str)| {
            let dialled = !r.2.is_empty()
                && print
                    .strip_prefix(r.2)
                    .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()));
            let web = print.contains('@') || print.starts_with("www.") || print.contains("://");
            print == r.1 || dialled || web && print.ends_with(r.3)
        };
        rows.iter().find(named).map(|r| r.4)
    })
}

/// The sign or the code of money at a word that holds an amount or stands beside it.
fn money(sheet: &Sheet, w: usize) -> Option<(&'static str, Option<&'static str>)> {
    let trim = |s: &'_ str| -> String {
        s.trim_matches(['(', ')', ',', ':', ';', '-', '−', '[', ']'])
            .to_owned()
    };
    let word = &sheet.words[w];
    let print = trim(&word.text);
    if let Some(code) = CODES.iter().find(|c| **c == print) {
        return Some((code, Some(code)));
    }
    let digit = |s: &str| {
        s.trim_start_matches(['(', '-', '−'])
            .starts_with(|c: char| c.is_ascii_digit())
    };
    let cents = |s: &str| {
        let s = s.trim_end_matches([')', '-']);
        s.len() > 3
            && matches!(s.as_bytes()[s.len() - 3], b'.' | b',')
            && s.ends_with(|c: char| c.is_ascii_digit())
    };
    let beside = |o: Option<usize>| -> &str {
        let word = o.and_then(|o| sheet.words.get(o));
        word.filter(|o| o.segment == sheet.words[w].segment)
            .map_or("", |o| o.text.as_str())
    };
    let next = beside(Some(w + 1));
    let last = beside(w.checked_sub(1));
    let known = |sign: &str| {
        let symbol = sign.chars().all(|c| !c.is_ascii_alphabetic());
        print
            .strip_prefix(sign)
            .is_some_and(|rest| digit(rest) || rest.is_empty() && (digit(next) || cents(last)))
            || symbol && print.strip_suffix(sign).is_some_and(digit)
    };
    if let Some((sign, code)) = SIGNS.iter().find(|s| known(s.0)) {
        return Some((sign, Some(code)));
    }
    // Signs that say nothing without a country. K 7 may be the name of a box.
    let bare = ["K", "kr", "kr."].into_iter().find(|s| *s == print)?;
    (cents(next)
        || cents(last)
        || sheet.words.get(w + 1).is_some_and(|n| digit(&n.text))
            && sheet.words.get(w + 2).is_some_and(|n| n.tied))
    .then_some((bare, None))
}

/// The currency of a paper: of its total, where that is known, or the one that most
/// of its amounts carry. The code is given when it is asked for or printed, and the
/// sign as it is printed otherwise.
fn currency(sheets: &[Sheet], total: Option<(usize, &[usize])>, coded: bool) -> Option<Said> {
    struct Seen {
        much: f32,
        at: (usize, usize),
        code: Option<&'static str>,
        named: bool,
    }
    let mut all: BTreeMap<&str, Seen> = BTreeMap::new();
    for (s, sheet) in sheets.iter().enumerate() {
        for w in 0..sheet.words.len() {
            let Some((sign, code)) = money(sheet, w) else {
                continue;
            };
            let named = code == Some(sign);
            let code = local(sign, sheets).or(code);
            let slot = all.entry(code.unwrap_or(sign)).or_insert(Seen {
                much: 0.,
                at: (s, w),
                code,
                named,
            });
            slot.much += if named { 4. } else { 1. };
            if total.is_some_and(|t| t.0 == s && t.1.contains(&w)) {
                slot.much += 1000.;
            }
            if named && !slot.named {
                (slot.at, slot.named) = ((s, w), true);
            }
        }
    }
    // The plain sign is that of the dollar the document names.
    if all.get("USD").is_some_and(|u| !u.named) {
        let other = ["CAD", "AUD", "NZD", "SGD", "NAD", "HKD", "MXN"]
            .into_iter()
            .find(|c| all.contains_key(c));
        if let Some(code) = other
            && let Some(dollars) = all.remove("USD")
            && let Some(slot) = all.get_mut(code)
        {
            slot.much = slot.much.max(dollars.much) + 1.;
        }
    }
    let mut order: Vec<Seen> = all.into_values().collect();
    order.sort_by(|a, b| b.much.total_cmp(&a.much));
    let rival = order.get(1).map_or(0., |o| o.much);
    let best = order.first()?;
    let (s, w) = best.at;
    let sure = if rival * 2. > best.much || rival > 0. && best.much > 1000. {
        0.5
    } else if best.named {
        0.9
    } else if best.code == Some("USD") {
        0.75
    } else {
        0.85
    };
    let sign = money(&sheets[s], w)?.0;
    Some(Said {
        sheet: s,
        words: vec![w],
        meaning: Some(
            best.code
                .filter(|_| coded || best.named)
                .unwrap_or(sign)
                .to_owned(),
        ),
        sure,
    })
}

/// Whether a schema asks for the code of a currency and not for what is printed.
fn coded(field: &Field) -> bool {
    let about = field.about.to_lowercase();
    let code = |s: &str| {
        s.split(|c: char| !c.is_alphanumeric())
            .any(|w| matches!(w, "code" | "iso" | "4217"))
    };
    matches!(field.kind, Kind::Choice(_))
        || code(&field.name.to_lowercase())
        || code(&about)
        || field.examples.iter().any(|e| CODES.contains(&e.as_str()))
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

fn one(s: &super::sheet::Segment) -> super::sheet::Segment {
    super::sheet::Segment {
        words: s.words.clone(),
        bbox: s.bbox,
        line: s.line,
        size: s.size,
    }
}

/// A piece of a line with the pieces behind it that are set alike and near.
fn spread(sheet: &Sheet, i: usize) -> super::sheet::Segment {
    let mut out = one(&sheet.segments[i]);
    let letters = |s: &super::sheet::Segment| {
        let mut words = sheet.words[s.words.clone()].iter();
        words.all(|w| !w.colon && w.text.starts_with(char::is_alphabetic))
    };
    if !letters(&out) {
        return out;
    }
    for next in &sheet.segments[i + 1..sheet.lines[out.line].end.max(i + 1)] {
        let size = out.size.max(4.);
        let alike = (next.size - out.size).abs() < 0.25 * size;
        if !alike || next.bbox.x - right(&out.bbox) > 4. * size || !letters(next) {
            break;
        }
        out.words.end = next.words.end;
        out.bbox = super::sheet::union(out.bbox, &next.bbox);
    }
    out
}

/// Whether a print names the paper or speaks of a tax on sales, and not of a firm.
fn speaks(words: &[super::sheet::Word]) -> bool {
    const TAXES: &[&str] = &["iva", "tva", "vat", "mwst", "ust", "btw", "gst", "moms"];
    let first = words.first().map_or("", |w| w.text.as_str());
    let paper = |t: &String| matches!(t.as_str(), "invoice" | "receipt" | "quotation");
    any(first, TAXES) || text::tokens(first).first().is_some_and(paper)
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
    // A name in large letters has wide gaps: its pieces on the line are one print.
    let whole: Vec<super::sheet::Segment> = (0..sheet.segments.len())
        .map(|i| spread(sheet, i))
        .collect();
    for (i, s) in whole.iter().enumerate() {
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
            || (i > 0 && whole[i - 1].words.contains(&s.words.start))
            || speaks(words)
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
        words: whole[at].words.clone().collect(),
        meaning: None,
        sure: (0.5 + 0.12 * (score - 1.1) + 0.15 * (score - rival)).min(0.9),
    })
}

/// Lines that stand above the name of the one who has to pay.
const ADDRESSED: &[&str] = &[
    "bill to",
    "billed to",
    "billing to",
    "billing address",
    "sold to",
    "invoice to",
    "invoiced to",
    "invoice address",
    "credit to",
    "credited to",
    "charge to",
    "customer",
    "client",
    "buyer",
    "rechnung an",
    "rechnungsadresse",
    "rechnungsanschrift",
    "rechnungsempfänger",
    "kunde",
    "facturé à",
    "facture à",
    "adresse de facturation",
    "facturar a",
    "facturado a",
    "cliente",
    "fatturato a",
    "factuuradres",
    "klant",
];

/// An order is written by the one who buys, and goes to the one who sells.
const ORDERED: &[&str] = &[
    "vendor",
    "supplier",
    "seller",
    "to",
    "order to",
    "lieferant",
    "fournisseur",
    "proveedor",
    "fornitore",
    "leverancier",
];

/// Whether the paper is an order: a title that says so, in the upper part.
fn order(sheet: &Sheet) -> bool {
    let end = sheet
        .words
        .iter()
        .map(|w| bottom(&w.bbox))
        .fold(0., f32::max);
    sheet.segments.iter().any(|s| {
        let title = line(sheet, s);
        s.bbox.y < 0.4 * end
            && matches!(
                title.as_str(),
                "purchase order" | "bestellung" | "orden de compra" | "bon de commande"
            )
    })
}

/// The words of a segment in small letters, without the marks around them.
fn line(sheet: &Sheet, segment: &super::sheet::Segment) -> String {
    let words = sheet.words[segment.words.clone()].iter();
    let words = words.map(|w| {
        w.text
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    });
    let words: Vec<String> = words.filter(|w| !w.is_empty()).collect();
    words.join(" ")
}

/// The name below a line such as Bill to, above the lines of its address.
fn addressed(sheets: &[Sheet], captions: &[&str]) -> Option<Said> {
    let sheet = sheets.first()?;
    let digits = |s: &super::sheet::Segment| {
        let words = &mut sheet.words[s.words.clone()].iter();
        words.any(|w| w.text.bytes().any(|b| b.is_ascii_digit()))
    };
    // Captions of the same rank stand in the order of the list.
    let mut spots: Vec<(usize, usize)> = Vec::new();
    for (i, s) in sheet.segments.iter().enumerate() {
        let said = line(sheet, s);
        if let Some(rank) = captions.iter().position(|c| *c == said) {
            spots.push((rank, i));
        }
    }
    spots.sort_unstable();
    spots.into_iter().find_map(|(_, i)| {
        let s = &sheet.segments[i];
        let size = s.size.max(4.);
        let mut below = sheet.lines[(s.line + 1).min(sheet.lines.len())..]
            .iter()
            .flat_map(|l| &sheet.segments[l.clone()])
            .take_while(|o| o.bbox.y - bottom(&s.bbox) < 9. * size)
            .filter(|o| (o.bbox.x - s.bbox.x).abs() < size);
        let name = below.next()?;
        let words = &sheet.words[name.words.clone()];
        let letters = words.iter().flat_map(|w| w.text.chars());
        let named = name.bbox.y - bottom(&s.bbox) < 3. * size
            && words.len() <= 9
            && words[0].text.starts_with(char::is_alphanumeric)
            && letters.filter(|c| c.is_alphabetic()).count() >= 3
            && !words.iter().any(|w| w.colon || w.text.contains('@'))
            && !ADDRESSED.contains(&line(sheet, name).as_str());
        // A street or a town with its code, and no other table or list.
        let kept = named && below.take(3).any(digits);
        kept.then(|| Said {
            sheet: 0,
            words: name.words.clone().collect(),
            meaning: None,
            sure: 0.85,
        })
    })
}

/// `total` holds the words of the total of the paper, where one was found.
pub fn read(
    ask: Ask,
    field: &Field,
    sheets: &[Sheet],
    total: Option<(usize, &[usize])>,
    habits: &super::habits::Habits,
) -> Option<Said> {
    match ask {
        Ask::Sender if sheets.first().is_some_and(order) => addressed(sheets, ORDERED),
        Ask::Sender => sender(sheets),
        Ask::Recipient if sheets.first().is_some_and(order) => sender(sheets),
        Ask::Recipient => addressed(sheets, ADDRESSED),
        Ask::Currency => {
            let mut said = currency(sheets, total, coded(field))?;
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
        Ask::Day => super::plain::day(sheets, habits),
        Ask::Taxed(buyer) => super::plain::taxed(sheets, buyer),
        Ask::Number => super::plain::number(sheets),
        Ask::Total => super::reckon::reckon(sheets, habits).map(|r| r.total),
        Ask::Tax => super::reckon::reckon(sheets, habits)?.tax,
        Ask::Premises => super::plain::premises(sheets, &sender(sheets)?),
    }
}
