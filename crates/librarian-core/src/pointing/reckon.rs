//! The total and the tax of a paper by what adds up, whatever they are called. Net and
//! tax make a total when the tax is a printed rate of the net. What was paid without
//! what was given back is one, and so is what the lines above add up to. An equation
//! chooses among printed amounts. It never makes one.
use super::{
    habits::Habits,
    letter::{CODES, SIGNS, Said},
    sheet::Sheet,
    text, value,
};
use std::collections::{BTreeMap, BTreeSet};

/// An amount with cents, printed on a line.
struct Print {
    cents: i64,
    sheet: usize,
    line: usize,
    words: Vec<usize>,
    /// Beside the sign or the code of a currency.
    signed: bool,
}

/// What the amounts of a paper and its lines say.
#[derive(Default)]
struct Paper {
    all: Vec<Print>,
    /// Printed rates, in hundredths of a percent.
    rates: BTreeSet<i64>,
    /// Amounts on a line that speaks of a total.
    named: BTreeSet<i64>,
    /// Lines that speak of money handed back.
    back: Vec<(usize, usize)>,
}

/// What a line with the word total can count instead.
const PARTS: &[&str] = &[
    "subtotal",
    "sub",
    "tax",
    "item",
    "itens",
    "items",
    "discount",
    "article",
    "quantity",
    "points",
    "savings",
    "saved",
    "net",
    "weight",
    "gross",
    "previous",
    "page",
    "excluding",
    "before",
    "change",
    "troco",
];

/// Money that is handed back.
const BACK: &[&str] = &[
    "change",
    "troco",
    "cambio",
    "vuelto",
    "rückgeld",
    "zurück",
    "monnaie",
    "rendu",
    "resto",
    "wechselgeld",
    "wisselgeld",
    "reszta",
];

/// The words of a line with the amounts whole that the reading tore: 9, 99.
fn mended(sheet: &Sheet, range: std::ops::Range<usize>) -> Vec<(String, usize, usize)> {
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    let two = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit());
    let ends = |s: &str| {
        let mut back = s.chars().rev();
        matches!(back.next(), Some(',' | '.')) && back.next().is_some_and(|c| c.is_ascii_digit())
    };
    for i in range {
        let word = sheet.words[i].text.as_str();
        if let Some(last) = out.last_mut() {
            let figure = last.0.ends_with(|c: char| c.is_ascii_digit());
            let torn = ends(&last.0) && two(word)
                || figure && word.strip_prefix([',', '.']).is_some_and(two);
            if torn {
                last.0 += word;
                last.2 = i + 1;
                continue;
            }
        }
        out.push((word.to_owned(), i, i + 1));
    }
    out
}

fn paper(sheets: &[Sheet], habits: &Habits) -> Paper {
    let mut paper = Paper::default();
    for (n, sheet) in sheets.iter().enumerate().take(3) {
        for (l, line) in sheet.lines.iter().enumerate() {
            let words = mended(
                sheet,
                sheet.segments[line.start].words.start..sheet.segments[line.end - 1].words.end,
            );
            let texts: Vec<&str> = words.iter().map(|w| w.0.as_str()).collect();
            let tied: Vec<bool> = words.iter().map(|w| sheet.words[w.1].tied).collect();
            let tokens: Vec<String> = texts.iter().flat_map(|w| text::tokens(w)).collect();
            let has = |any: &[&str]| tokens.iter().any(|t| any.contains(&t.as_str()));
            let total = |t: &str| t == "total" || text::nearly(t, "total");
            let named = !has(PARTS)
                && (tokens.iter().any(|t| total(t))
                    || tokens.windows(2).any(|t| total(&t.concat())));
            if has(BACK) {
                paper.back.push((n, l));
            }
            // A rate stands with its sign, or in a column of rates without.
            let rates = texts.iter().filter_map(|w| {
                let own = w.trim_end_matches('%');
                let whole = own.len() <= 2 && own.bytes().all(|b| b.is_ascii_digit());
                let rate = value::amount(own, habits.comma)?;
                (w.len() > own.len() || !whole || rate >= 3.).then_some(rate)
            });
            let rates = rates.filter(|r| *r > 0. && *r <= 30.);
            paper.rates.extend(rates.map(|r| (r * 100.).round() as i64));
            let mut from = 0;
            while let Some((found, _)) =
                value::find(value::Sort::Money, &texts[from..], &tied[from..], habits)
            {
                let (a, b) = (from + found.start, from + found.end);
                from = b;
                let print = texts[a..b].join(" ");
                // Two figures after the mark: counts and codes are no amounts here.
                let bare = print.trim_end_matches(|c: char| !c.is_ascii_digit());
                let cents = bare.rfind([',', '.']).is_some_and(|m| bare.len() - m == 3);
                let much = value::amount(&print, habits.comma);
                let Some(much) = much.filter(|v| cents && *v > 0. && *v < 1e12) else {
                    continue;
                };
                let cents = (much * 100.).round() as i64;
                if named {
                    paper.named.insert(cents);
                }
                let beside = |i: usize| {
                    texts
                        .get(i)
                        .is_some_and(|w| CODES.contains(w) || SIGNS.iter().any(|s| *w == s.0))
                };
                paper.all.push(Print {
                    cents,
                    sheet: n,
                    line: l,
                    words: (words[a].1..words[b - 1].2).collect(),
                    signed: SIGNS.iter().any(|s| print.contains(s.0))
                        || beside(b)
                        || a > 0 && beside(a - 1),
                });
            }
        }
    }
    paper
}

/// The total of a paper and its tax.
pub struct Reckoned {
    pub total: Said,
    pub tax: Option<Said>,
}

pub fn reckon(sheets: &[Sheet], habits: &Habits) -> Option<Reckoned> {
    let paper = paper(sheets, habits);
    let all = &paper.all;
    // An equation among very many amounts comes out by chance.
    if all.is_empty() || all.len() > 150 {
        return None;
    }
    let sums: BTreeSet<i64> = all.iter().map(|p| p.cents).collect();
    // What was given back stands on the line that says so, or on the next.
    let on = |n: usize, l: usize| all.iter().filter(move |p| p.sheet == n && p.line == l);
    let change: BTreeSet<i64> = paper
        .back
        .iter()
        .filter_map(|&(n, l)| on(n, l).next_back().or_else(|| on(n, l + 1).next_back()))
        .map(|p| p.cents)
        .collect();
    let mut score: BTreeMap<i64, f32> = BTreeMap::new();
    let mut proved: BTreeSet<i64> = BTreeSet::new();
    let mut give = |t: i64, much: f32, proof: bool| {
        *score.entry(t).or_default() += much;
        if proof {
            proved.insert(t);
        }
    };
    // The tax is a printed rate of the net, to the cent that was rounded.
    let rated = |net: i64, tax: i64| {
        let of = |r: &i64| (net * r - tax * 10_000).abs() <= 10_100;
        paper.rates.iter().any(of)
    };
    // Every total with a tax that goes with it.
    let mut whole: BTreeMap<i64, i64> = BTreeMap::new();
    let mut lined: BTreeSet<i64> = BTreeSet::new();
    for &t in &sums {
        let pairs = sums.iter().copied();
        let pairs: Vec<i64> = pairs
            .filter(|x| *x < t - x && sums.contains(&(t - x)))
            .collect();
        if let Some(&tax) = pairs.iter().find(|x| rated(t - **x, **x)) {
            whole.insert(t, tax);
            give(t, 3., true);
        } else if !pairs.is_empty() {
            give(t, 0.7, false);
        }
        // Prices with the tax inside: the tax alone is printed.
        let inside = |x: &i64| {
            let part = |r: &i64| (t * r - x * (10_000 + r)).abs() * 2 <= 10_000 + r;
            *x >= 5 && *x < t && paper.rates.iter().any(part)
        };
        if sums.iter().any(inside) {
            give(t, 1.5, false);
        }
        if change.iter().any(|c| *c != t && sums.contains(&(t + c))) {
            give(t, 3., true);
        }
        if all.iter().filter(|p| p.cents == t).any(|p| adds(all, p)) {
            lined.insert(t);
            give(t, 1.5, false);
        }
        if all.iter().filter(|p| p.cents == t).count() >= 3 {
            give(t, 1., false);
        }
        if paper.named.contains(&t) {
            give(t, 2., false);
        }
    }
    // The rows of several rates make a total each, and these make that of the paper.
    let mut parts: BTreeSet<i64> = BTreeSet::new();
    let mut made: BTreeMap<i64, Option<i64>> = BTreeMap::new();
    for &t in &sums {
        for (&x, tax) in whole
            .iter()
            .filter(|(x, _)| **x < t && sums.contains(&(t - **x)))
        {
            let other = whole.get(&(t - x));
            if other.is_some() || paper.named.contains(&t) || lined.contains(&t) {
                let both = other.map(|o| o + tax);
                let known = made.entry(t).or_default();
                *known = known.or(both.filter(|b| sums.contains(b)));
                parts.extend([x, t - x]);
            }
        }
    }
    for &t in made.keys() {
        give(t, 5., true);
    }
    if let Some(only) = all.first().filter(|p| sums.len() == 1 && p.signed) {
        give(only.cents, 3., false);
    }
    let mut order: Vec<(i64, f32)> = score
        .into_iter()
        .filter(|(t, _)| made.contains_key(t) || !parts.contains(t))
        .collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.0.cmp(&a.0)));
    let &(best, much) = order.first()?;
    let margin = much - order.get(1).map_or(0., |o| o.1);
    let sure = match margin {
        m if m >= 1.5 && much >= 3. && proved.contains(&best) => 0.92,
        m if m >= 1.5 && much >= 3. => 0.8,
        m if m >= 1. => 0.6,
        _ => 0.5,
    };
    let tax = match made.get(&best) {
        Some(tax) => *tax,
        None => whole.get(&best).copied(),
    };
    Some(Reckoned {
        total: said(all, best, sure)?,
        tax: tax.and_then(|t| said(all, t, sure)),
    })
}

/// Whether the last amounts of consecutive lines above add up to it.
fn adds(all: &[Print], p: &Print) -> bool {
    let mut column: Vec<(usize, i64)> = Vec::new();
    for q in all.iter().filter(|q| q.sheet == p.sheet && q.line < p.line) {
        match column.last_mut().filter(|c| c.0 == q.line) {
            Some(c) => c.1 = q.cents,
            None => column.push((q.line, q.cents)),
        }
    }
    (2..=column.len()).any(|end| {
        let mut sum = 0;
        column[..end].iter().rev().enumerate().any(|(i, c)| {
            sum += c.1;
            i > 0 && sum == p.cents
        })
    })
}

/// The print of an amount, beside a sign of money where there is one.
fn said(all: &[Print], cents: i64, sure: f32) -> Option<Said> {
    let mut own = all.iter().filter(|p| p.cents == cents);
    let first = own.next()?;
    let print = if first.signed {
        first
    } else {
        own.find(|p| p.signed).unwrap_or(first)
    };
    Some(Said {
        sheet: print.sheet,
        words: print.words.clone(),
        meaning: None,
        sure,
    })
}
