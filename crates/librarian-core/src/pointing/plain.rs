//! What a paper says without a caption that a schema would know: its own date,
//! beside the time on a receipt; the tax numbers of its two parties, which every
//! country calls by a word of its own; and where the sender has his premises.
use super::{
    check,
    letter::Said,
    sheet::{Segment, Sheet, Word, right},
    text, value,
};
use std::ops::Range;

fn clean(word: &str) -> String {
    let kept = word.chars().filter(|c| c.is_alphanumeric());
    kept.collect::<String>().to_lowercase()
}

/// A date of something else: payment, delivery, a period, a law.
const OTHER: &[&str] = &[
    "due",
    "until",
    "valid",
    "validade",
    "expires",
    "expiry",
    "expiration",
    "vencimento",
    "pay",
    "delivery",
    "delivered",
    "ship",
    "shipped",
    "order",
    "period",
    "start",
    "end",
    "between",
    "birth",
    "born",
    "since",
    "até",
    "ate",
    "lei",
    "law",
    "decreto",
    "return",
    "returns",
    "trocas",
    "lieferdatum",
    "livraison",
    "consegna",
    "entrega",
    "effective",
    "next",
    "previous",
    "arrival",
    "departure",
    "loss",
    "service",
];

/// 14:35 or 14:35:07.
fn clock(word: &str) -> bool {
    let mut parts = word.trim_matches(|c: char| !c.is_ascii_digit()).split(':');
    let two = |p: Option<&str>, least: usize| {
        p.is_some_and(|p| (least..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
    };
    two(parts.next(), 1) && two(parts.next(), 2)
}

/// The date of the paper itself.
pub fn day(sheets: &[Sheet], habits: &super::habits::Habits) -> Option<Said> {
    struct Spot {
        said: (u32, u32, u32),
        at: (usize, Vec<usize>),
        score: f32,
        times: usize,
        open: bool,
    }
    let mut spots: Vec<Spot> = Vec::new();
    for (n, sheet) in sheets.iter().enumerate().take(3) {
        for line in &sheet.lines {
            let all = sheet.segments[line.start].words.start
                ..sheet.segments[line.end.max(line.start + 1) - 1].words.end;
            let texts: Vec<&str> = sheet.words[all.clone()]
                .iter()
                .map(|w| w.text.as_str())
                .collect();
            let mut from = 0;
            while let Some((found, sure)) =
                value::find(value::Sort::Date, &texts[from..], &[], &Default::default())
            {
                let (a, b) = (from + found.start, from + found.end);
                from = b;
                let print = texts[a..b].join(" ");
                // Three figures of a table row are no date.
                let marked = print.contains(|c: char| "-/.".contains(c) || c.is_alphabetic());
                // A year that no paper bears yet is a figure read wrong.
                let known = value::date(&print, false)
                    .filter(|d| marked && sure > 0.7 && (1950..2050).contains(&d.0));
                let Some((y, m, d, open)) = known else {
                    continue;
                };
                // The words before it on the line, or the print right above it.
                let mut before: Vec<String> = texts[a.saturating_sub(6)..a]
                    .iter()
                    .flat_map(|w| text::tokens(w))
                    .collect();
                if a == 0 || before.is_empty() {
                    let own = &sheet.words[all.start + a].bbox;
                    let here = sheet.words[all.start + a].segment;
                    let above = sheet.segments[..here].iter().rev().find(|s| {
                        s.line < sheet.segments[here].line
                            && s.bbox.x < right(own)
                            && right(&s.bbox) > own.x
                    });
                    let near = above.filter(|s| own.y - s.bbox.y < 3. * s.size.max(4.));
                    before.extend(near.into_iter().flat_map(|s| {
                        let words = sheet.words[s.words.clone()].iter();
                        words.flat_map(|w| text::tokens(&w.text))
                    }));
                }
                if before.iter().any(|t| OTHER.contains(&t.as_str())) {
                    continue;
                }
                let flag = |b: bool, much: f32| if b { much } else { 0. };
                let score = flag(before.last().is_some_and(|t| t == "date"), 1.)
                    + flag(texts.iter().any(|w| clock(w)), 0.7)
                    + flag(n == 0, 0.2);
                let at = (n, (all.start + a..all.start + b).collect());
                match spots.iter_mut().find(|s| s.said == (y, m, d)) {
                    Some(s) => {
                        s.times += 1;
                        if score > s.score {
                            (s.score, s.at) = (score, at);
                        }
                    }
                    None => spots.push(Spot {
                        said: (y, m, d),
                        at,
                        score,
                        times: 1,
                        open,
                    }),
                }
            }
        }
    }
    let score = |s: &Spot| s.score + 0.3 * (s.times.min(3) - 1) as f32;
    let best = spots
        .iter()
        .rev()
        .max_by(|a, b| score(a).total_cmp(&score(b)))?;
    let rival = spots
        .iter()
        .filter(|s| s.said != best.said)
        .map(score)
        .fold(f32::NEG_INFINITY, f32::max);
    let sure: f32 = if spots.len() == 1 {
        if score(best) > 0.6 { 0.85 } else { 0.75 }
    } else if score(best) >= rival + 0.3 {
        0.7
    } else {
        0.5
    };
    // 03/04/2026 on a paper that does not say which comes first.
    let open = best.open && !habits.told;
    Some(Said {
        sheet: best.at.0,
        words: best.at.1.clone(),
        meaning: None,
        sure: if open { sure.min(0.55) } else { sure },
    })
}

/// What the number of a taxpayer is called.
const TAXPAYER: &[&str] = &[
    "nif",
    "nipc",
    "contribuinte",
    "contrib",
    "cif",
    "cnpj",
    "abn",
    "gstin",
    "siret",
    "siren",
    "ustid",
    "ustidnr",
    "steuernummer",
    "uid",
    "piva",
    "partitaiva",
    "nip",
    "dic",
    "ico",
    "trn",
    "tin",
    "ein",
    "cvr",
    "orgnr",
    "vatin",
    "tpin",
    "rnc",
    "rfc",
    "cuit",
];

/// Print that speaks of the one who buys.
const BUYER: &[&str] = &[
    "customer",
    "cliente",
    "clt",
    "consumidor",
    "adquirente",
    "comprador",
    "buyer",
    "acheteur",
    "käufer",
    "acquirente",
    "klient",
    "sold",
    "billed",
];

/// Whose tax number a field asks for: that of the buyer or that of the sender.
pub fn taxpayer(name: &str) -> Option<bool> {
    let words = text::tokens(name);
    let has = |any: &[&str]| words.iter().any(|w| any.contains(&w.as_str()));
    let number = has(&["tax"]) && has(&["identifier", "number", "registration"]);
    if !(number || has(TAXPAYER)) {
        return None;
    }
    let known: &[&str] = &[
        "tax",
        "identifier",
        "number",
        "registration",
        "supplier",
        "company",
        "merchant",
        "store",
        "issuer",
        "sender",
        "customer",
        "recipient",
        "of",
        "the",
        "federal",
    ];
    let known = |w: &String| known.contains(&w.as_str()) || TAXPAYER.contains(&w.as_str());
    words
        .iter()
        .all(known)
        .then(|| has(&["customer", "recipient"]))
}

/// The word of a taxpayer that a print holds, also one that was shortened or that the
/// reading tore: Contr., ribuinte.
pub fn taxpayers(print: &str) -> Option<&'static str> {
    let own = clean(print);
    let whole = TAXPAYER.iter().find(|t| **t == own);
    let torn = || {
        let mut long = TAXPAYER.iter().filter(|t| t.len() >= 8);
        long.find(|t| own.len() >= 5 && (t.ends_with(own.as_str()) || t.starts_with(own.as_str())))
    };
    // NIF/CRC, N.Contrib, NIF:
    let part = || {
        print
            .split(|c: char| !c.is_alphanumeric())
            .find_map(|p| TAXPAYER.iter().find(|t| **t == p.to_lowercase()))
    };
    whole.or_else(torn).or_else(part).copied()
}

/// Print before a number of a telephone, a card or a capital.
const REACHED: &[&str] = &[
    "phone", "fax", "mobile", "card", "visa", "account", "capital",
];

/// The part of a paper: over its title and date stands who sent it, and at its foot
/// where he is registered.
#[derive(Clone, Copy, PartialEq)]
enum Zone {
    Head,
    Body,
    Foot,
    /// The title comes first, and the place tells nothing.
    Open,
}

/// The line of the title or the date of a sheet, whichever comes first.
fn begins(sheet: &Sheet) -> Option<usize> {
    let line = |l: &Range<usize>| {
        let words =
            &sheet.words[sheet.segments[l.start].words.start..sheet.segments[l.end - 1].words.end];
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        let title = words
            .iter()
            .flat_map(|w| text::tokens(&w.text))
            .any(|t| matches!(t.as_str(), "invoice" | "receipt") || text::nearly(&t, "fatura"));
        title
            || value::find(value::Sort::Date, &texts, &[], &Default::default())
                .is_some_and(|d| d.1 > 0.7)
    };
    sheet.lines.iter().position(line)
}

/// A number that can be that of a taxpayer.
struct Payer {
    print: String,
    buyer: bool,
    zone: Zone,
    sure: f32,
    sheet: usize,
    words: Vec<usize>,
}

fn payers(sheets: &[Sheet]) -> Vec<Payer> {
    let mut all: Vec<Payer> = Vec::new();
    for (n, sheet) in sheets.iter().enumerate().take(3) {
        let print_of = |l: usize| {
            let line = &sheet.lines[l];
            sheet.segments[line.start].words.start..sheet.segments[line.end - 1].words.end
        };
        let speaks = |range: Range<usize>| {
            sheet.words[range]
                .iter()
                .flat_map(|w| text::tokens(&w.text))
                .any(|t| BUYER.contains(&t.as_str()))
        };
        let title = begins(sheet).filter(|l| *l > 2);
        for here in 0..sheet.lines.len() {
            let zone = match title {
                Some(l) if here < l => Zone::Head,
                Some(_) if here * 5 >= sheet.lines.len() * 4 => Zone::Foot,
                Some(_) => Zone::Body,
                None => Zone::Open,
            };
            let line = print_of(here);
            let mut from = line.start;
            while let Some(start) = (from..line.end).find(|&i| starts(&sheet.words[i].text)) {
                let end = (start + 1..line.end)
                    .find(|&i| !goes_on(&sheet.words[i].text))
                    .unwrap_or(line.end);
                from = end;
                // The caption may be set against the number: NIF:501234567.
                let first = sheet.words[start].text.as_str();
                let digit = first.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
                let cut = match first[..digit].rfind([':', '.', '-']) {
                    Some(i) => i + 1,
                    None if taxpayers(&first[..digit]).is_some() => digit,
                    None => 0,
                };
                let before = &sheet.words[start.saturating_sub(5).max(line.start)..start];
                // What stands before another number, or before Tel., is not its caption.
                let ends = |w: &Word| {
                    let digits = w.text.bytes().filter(u8::is_ascii_digit).count();
                    let tokens = text::tokens(&w.text);
                    digits >= 3 || tokens.iter().any(|t| REACHED.contains(&t.as_str()))
                };
                let behind = before.iter().rposition(ends).map_or(0, |i| i + 1);
                let reached = behind > 0 && ends(&before[behind - 1]);
                let before = &before[behind..];
                let word = taxpayers(&first[..cut])
                    .or_else(|| before.iter().rev().find_map(|w| taxpayers(&w.text)));
                // As many groups as make a number that was issued, or nine places.
                let mut print = clean(&first[cut..]);
                let mut last = start + 1;
                let mut longer = print.clone();
                let mut issued = check::issued(word.unwrap_or(""), &print);
                for (i, next) in sheet.words[start + 1..end].iter().enumerate() {
                    let short = longer.len() < 9;
                    longer += &clean(&next.text);
                    let now = check::issued(word.unwrap_or(""), &longer);
                    if short && issued != Some(true) || now == Some(true) {
                        (print, last, issued) = (longer.clone(), start + 2 + i, now);
                    }
                }
                let digits = print.bytes().filter(u8::is_ascii_digit).count();
                if !(7..=15).contains(&digits) {
                    continue;
                }
                let near: Vec<String> = before
                    .iter()
                    .rev()
                    .take(3)
                    .flat_map(|w| text::tokens(&w.text))
                    .chain(text::tokens(&first[..cut]))
                    .collect();
                let near = |any: &[&str]| near.iter().any(|t| any.contains(&t.as_str()));
                // VAT Reg No, Tax ID: two words say it.
                let called = word.is_some()
                    || near(&["tax"]) && near(&["identifier", "number", "reg", "registration"]);
                let sure = match (called, issued) {
                    (true, Some(true)) => 0.9,
                    (true, None) => 0.7,
                    // As it was read, it was never issued to anybody.
                    (true, Some(false)) => 0.5,
                    // A number without a known caption is one only with a prefix.
                    (false, Some(true))
                        if !reached && !near(REACHED) && print.starts_with(char::is_alphabetic) =>
                    {
                        0.75
                    }
                    _ => continue,
                };
                let part = (here.saturating_sub(3)..here)
                    .rev()
                    .any(|l| speaks(print_of(l)));
                let buyer = speaks(line.start..start) || part;
                let new = Payer {
                    print,
                    buyer,
                    zone,
                    sure,
                    sheet: n,
                    words: (start..last).collect(),
                };
                // One digit apart is the same number read twice.
                let same = |a: &Payer| {
                    let pairs = a.print.bytes().zip(new.print.bytes());
                    a.print.len() == new.print.len() && pairs.filter(|(x, y)| x != y).count() <= 1
                };
                match all.iter_mut().find(|a| same(a)) {
                    Some(a) => {
                        a.buyer &= new.buyer;
                        if new.sure > a.sure {
                            *a = Payer {
                                buyer: a.buyer,
                                zone: a.zone,
                                ..new
                            };
                        }
                    }
                    None => all.push(new),
                }
            }
        }
    }
    all
}

/// The beginning of a number: figures, perhaps behind a caption or the letters of a
/// country.
fn starts(print: &str) -> bool {
    let digit = print.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    let from = print[..digit].rfind([':', '.', '-']).map_or(0, |i| i + 1);
    let own = &print[from..];
    let digits = own.bytes().filter(u8::is_ascii_digit).count();
    let letters = own.chars().filter(|c| c.is_alphabetic()).count();
    digits > 0 && letters <= 3 && !own.contains([',', '%', '/', '€', '$'])
}

fn goes_on(print: &str) -> bool {
    let mut letters = print.chars();
    letters.all(|c| c.is_ascii_digit() || matches!(c, '.' | '-'))
}

/// The tax number of the buyer, or of the one who sent the paper.
pub fn taxed(sheets: &[Sheet], buyer: bool) -> Option<Said> {
    let all = payers(sheets);
    let plain: Vec<&Payer> = all.iter().filter(|a| !a.buyer).collect();
    let within = |zone: Zone| plain.iter().find(|a| a.zone == zone).copied();
    // The sender comes first where the place tells nothing.
    let sender = within(Zone::Head)
        .map(|a| (a, 0.95))
        .or_else(|| within(Zone::Foot).map(|a| (a, 0.8)))
        .or_else(|| within(Zone::Open).map(|a| (a, 0.9)));
    let (found, share) = if buyer {
        // A number in the body is the buyer's when the sender has another.
        let other = plain.iter().find(|a| match a.zone {
            Zone::Body => sender.is_some(),
            Zone::Open => sender.is_some_and(|s| s.0.print != a.print) && plain.len() == 2,
            _ => false,
        });
        let marked = all.iter().find(|a| a.buyer).map(|a| (a, 0.95));
        marked.or_else(|| other.map(|a| (*a, if a.zone == Zone::Body { 0.85 } else { 0.7 })))?
    } else {
        sender?
    };
    let first = &sheets[found.sheet].words[found.words[0]].text;
    let glued = !clean(first).starts_with(&found.print) && !found.print.starts_with(&clean(first));
    Some(Said {
        sheet: found.sheet,
        words: found.words.clone(),
        meaning: glued.then(|| found.print.to_uppercase()),
        sure: found.sure * share,
    })
}

/// Words of a line about the firm that is no address: its capital, its register.
const FIRM: &[&str] = &[
    "capital",
    "kapital",
    "cap",
    "social",
    "registada",
    "registered",
    "register",
    "crc",
    "hrb",
    "hrg",
    "rcs",
    "nib",
    "iban",
    "bic",
    "swift",
];

/// Whether a line has a postcode beside a town: 3030-327 Coimbra, 75011 Paris,
/// 1016 AB Amsterdam, Austin, TX 78701, London SW1A 1AA.
fn town(print: &[&str]) -> bool {
    let word = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
    let words: Vec<String> = print
        .iter()
        .map(|w| word(w))
        .filter(|w| !w.is_empty())
        .collect();
    let figures = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit());
    let letters = |i: usize| {
        words.get(i).is_some_and(|w| {
            w.chars().filter(|c| c.is_alphabetic()).count() >= 2
                && w.chars().filter(char::is_ascii_digit).count() <= 1
        })
    };
    words.iter().enumerate().any(|(i, w)| {
        let (front, back) = w.split_once(['-', '–']).unwrap_or((w, ""));
        let parted = front.len() == 4 && back.len() == 3 || front.len() == 5 && back.len() == 4;
        let whole = back.is_empty() && matches!(front.len(), 4 | 5);
        let year = front.len() == 4
            && back.is_empty()
            && (front.starts_with("19") || front.starts_with("20"));
        let coded = figures(front) && (parted && figures(back) || whole && !year);
        // The two halves of a British code: SW1A 1AA.
        let outward = w.len() <= 4
            && w.starts_with(|c: char| c.is_ascii_uppercase())
            && w.ends_with(|c: char| c.is_ascii_alphanumeric())
            && w.bytes().any(|b| b.is_ascii_digit())
            && words.get(i + 1).is_some_and(|n| {
                let n = n.as_bytes();
                n.len() == 3 && n[0].is_ascii_digit() && n[1..].iter().all(u8::is_ascii_uppercase)
            });
        let state = i > 0 && super::post::abbreviated(&words[i - 1]);
        coded && (letters(i + 1) || state) || outward && i > 0 && letters(i - 1)
    })
}

/// The address of the sender: the first line with a postcode and its town below the
/// name, and the street above it.
pub fn premises(sheets: &[Sheet], name: &Said) -> Option<Said> {
    let sheet = sheets.get(name.sheet)?;
    let own: &Segment = &sheet.segments[sheet.words[*name.words.first()?].segment];
    let size = own.size.max(4.);
    let print = |s: &Segment| -> Vec<&str> {
        let words = sheet.words[s.words.clone()].iter();
        words.map(|w| w.text.as_str()).collect()
    };
    let other = |s: &Segment| {
        print(s).iter().any(|w| {
            let own = clean(w);
            let tokens = text::tokens(w);
            w.contains('@')
                || w.to_lowercase().starts_with("www.")
                || clock(w)
                || FIRM.contains(&own.as_str())
                || taxpayers(w).is_some()
                || tokens.iter().any(|t| {
                    matches!(
                        t.as_str(),
                        "phone" | "fax" | "email" | "tax" | "invoice" | "date" | "receipt"
                    )
                })
        })
    };
    let mut lines: Vec<&Segment> = Vec::new();
    let mut below = own.bbox.y;
    for line in sheet.lines.iter().skip(own.line + 1).take(8) {
        // Aligned with the name at the left, in the middle or at the right.
        let middle = |s: &Segment| s.bbox.x + s.bbox.w / 2.;
        let near = sheet.segments[line.clone()].iter().find(|s| {
            (s.bbox.x - own.bbox.x).abs() < 1.5 * size
                || (middle(s) - middle(own)).abs() < 2. * size
                || (right(&s.bbox) - right(&own.bbox)).abs() < 1.5 * size
        });
        let Some(s) = near else { continue };
        if s.bbox.y - below > 4. * size {
            break;
        }
        below = s.bbox.y;
        lines.push(s);
    }
    let last = lines.iter().position(|s| town(&print(s)) && !other(s))?;
    // The street has a number. A line of the postcode alone takes what stands above it.
    let numbered = |s: &Segment| {
        print(s)
            .iter()
            .any(|w| w.bytes().any(|b| b.is_ascii_digit()))
    };
    let alone = lines[last].words.len() <= 4;
    let mut first = last;
    while first > 0 && last - first < 2 {
        let above = lines[first - 1];
        let street = numbered(above) || first == last && alone;
        if other(above) || !street {
            break;
        }
        first -= 1;
    }
    Some(Said {
        sheet: name.sheet,
        words: lines[first..=last]
            .iter()
            .flat_map(|s| s.words.clone())
            .collect(),
        meaning: None,
        sure: if last > first || !alone { 0.7 } else { 0.55 },
    })
}

/// The letters of a series before the number of a paper: FT, FAC.
fn series(print: &str) -> bool {
    let w = print.trim_matches(|c: char| !c.is_alphanumeric());
    let other = |t: &String| {
        let t = t.as_str();
        matches!(t, "n" | "number" | "identifier" | "date" | "phone" | "tax")
            || TAXPAYER.contains(&t)
    };
    (1..=5).contains(&w.len())
        && w.bytes().any(|b| b.is_ascii_uppercase())
        && w.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && !text::tokens(w).iter().any(other)
}

/// The number of the paper: a code behind the name of the paper, or with a series
/// before it, FT A/123.
pub fn number(sheets: &[Sheet]) -> Option<Said> {
    let mut best: Option<Said> = None;
    for (n, sheet) in sheets.iter().enumerate().take(2) {
        for line in &sheet.lines {
            let range =
                sheet.segments[line.start].words.start..sheet.segments[line.end - 1].words.end;
            let words = &sheet.words[range.clone()];
            let count = |s: &str| s.bytes().filter(u8::is_ascii_digit).count();
            let mut paper = false;
            // Refer Inv No speaks of another paper.
            let mut foreign = false;
            let mut i = 0;
            while i < words.len() {
                // B05 / 181486: the parts of a code around its stroke.
                let mut end = i + 1;
                let mut whole = words[i].text.clone();
                while end < words.len()
                    && end < i + 3
                    && count(&words[end].text) + count(&whole) > 0
                    && (whole.ends_with('/') || words[end].text.starts_with('/'))
                {
                    whole += &words[end].text;
                    end += 1;
                }
                let own = whole.trim_matches(|c: char| !c.is_alphanumeric());
                let digits = count(own);
                let made = |c: char| c.is_ascii_alphanumeric() || "/-.".contains(c);
                let next: Vec<&str> = words[i..].iter().take(5).map(|w| w.text.as_str()).collect();
                let dated = value::find(value::Sort::Date, &next, &[], &Default::default())
                    .is_some_and(|d| d.0.start == 0);
                if digits < 3 || !own.chars().all(made) || dated || clock(&whole) {
                    let tokens = text::tokens(&whole);
                    let names = tokens.iter().any(|t| {
                        matches!(t.as_str(), "invoice" | "receipt" | "document" | "doc")
                            || text::nearly(t, "fatura")
                    });
                    // Fatura simplificada N. FR 1/1072: what may stand between.
                    // The number of something else has a word of its own before it.
                    let other = |t: &String| {
                        const OTHERS: &[&str] = &[
                            "tax", "phone", "fax", "date", "customer", "order", "account", "page",
                            "delivery", "amount", "total",
                        ];
                        OTHERS.contains(&t.as_str()) || TAXPAYER.contains(&t.as_str())
                    };
                    let other = whole.contains('@') || tokens.iter().any(other);
                    let bridge = own.chars().count() <= 4
                        || digits > 0
                        || tokens.iter().any(|t| t == "number" || t == "simplified")
                        || text::nearly(&own.to_lowercase(), "simplificada");
                    const POINTS: &[&str] = &["ref", "refer", "reference", "against", "relates"];
                    foreign |= tokens.iter().any(|t| POINTS.contains(&t.as_str()));
                    paper = !dated && !other && !foreign && (names || paper && bridge);
                    i += 1;
                    continue;
                }
                // The series may be set against a caption: Recibo:FS 127/32.
                let before = i.checked_sub(1).map(|b| words[b].text.as_str());
                let set = before.and_then(|b| b.rsplit_once(':')).map(|b| b.1);
                let led = before.is_some_and(series);
                let set = set.filter(|s| series(s));
                // A series can have figures of its own: FR F600 20/550.
                let follows = |w: &Word| w.text.contains('/') && count(&w.text) >= 2;
                if !own.contains('/') && series(own) && words.get(end).is_some_and(follows) {
                    end += 1;
                }
                let lead = led || set.is_some();
                let slash = own.contains('/') || end > i + 1;
                let sure = match (paper, lead, slash) {
                    (true, true, _) | (true, _, true) => 0.85,
                    (true, false, false) if digits >= 4 => 0.65,
                    (false, true, true) => 0.75,
                    _ => 0.,
                };
                if sure > best.as_ref().map_or(0.5, |b| b.sure) {
                    let first = i - usize::from(led);
                    let print = |w: &Word| w.text.clone();
                    let rest = words[i..end]
                        .iter()
                        .map(print)
                        .collect::<Vec<_>>()
                        .join(" ");
                    best = Some(Said {
                        sheet: n,
                        words: (range.start + first..range.start + end).collect(),
                        meaning: set.map(|s| format!("{s} {rest}")),
                        sure,
                    });
                }
                paper = false;
                i = end;
            }
        }
    }
    best
}
