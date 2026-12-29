//! Invoice data that a file carries beside its pages (EN 16931), and what the
//! pages show of it.
use super::{PageInput, Rect, Word};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A value of the data and the place on the pages that shows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Stated {
    /// As the data writes it. Dates have the form `2026-01-31`.
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<Rect>,
}

impl From<String> for Stated {
    fn from(value: String) -> Self {
        Stated {
            value,
            page: None,
            bbox: None,
        }
    }
}

type Field = Option<Stated>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Party {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Field,
    /// The number for value-added tax.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vat: Field,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub address: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Item {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Field,
    /// The code of the unit, such as `C62` for one piece and `HUR` for an hour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tax_rate: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Field,
    /// A heading or a remark among the lines. Its amount is not part of the total.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub uncounted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Tax {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub basis: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Field,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Totals {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowances: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charges: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub net: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tax: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gross: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prepaid: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rounding: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payable: Field,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Invoice {
    /// The name of the file inside the source that states these values.
    pub file: String,
    /// `cii` or `ubl`, the two forms of a European electronic invoice.
    pub syntax: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The code of the kind: 380 is an invoice, 381 a credit note.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issued: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Field,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    pub seller: Party,
    pub buyer: Party,
    /// The bank accounts to pay to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Stated>,
    pub lines: Vec<Item>,
    pub taxes: Vec<Tax>,
    pub totals: Totals,
    /// Values that no page shows, and sums that do not come out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub differences: Vec<String>,
    /// Every number of the data, read into a field or not.
    #[serde(skip)]
    pub numbers: Vec<String>,
}

/// Hundred-millionths, so that amounts and prices compare exactly.
type Exact = i128;
const ONE: Exact = 100_000_000;
const CENT: Exact = ONE / 100;

/// A decimal number as XML writes it.
fn exact(text: &str) -> Option<Exact> {
    let text = text.trim();
    let (below, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let part = part.trim_end_matches('0');
    let plain = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    if whole.len() + part.len() == 0 || whole.len() > 18 || part.len() > 8 {
        return None;
    }
    if !plain(whole) || !plain(part) {
        return None;
    }
    let value: Exact = format!("{whole}{part:0<8}").parse().ok()?;
    Some(if below { -value } else { value })
}

/// The sizes that a printed number can mean: `1,234` is a thousand or a little
/// more than one. The sign is left out, for credit notes print it in many ways.
fn printed(text: &str) -> Vec<Exact> {
    let mark = |c: char| matches!(c, '.' | ',' | '\'' | '’' | '\u{a0}' | '\u{202f}' | ' ');
    let text = text.trim_matches(|c: char| !c.is_ascii_digit());
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit() || mark(c)) {
        return Vec::new();
    }
    let marks: Vec<(usize, char)> = text.char_indices().filter(|(_, c)| mark(*c)).collect();
    let grouped = || -> Option<Exact> {
        let mut groups = text.split(mark);
        let first = groups.next()?.len();
        ((1..=3).contains(&first) && groups.all(|group| group.len() == 3)).then_some(())?;
        exact(&text.replace(mark, ""))
    };
    let Some(&(at, last)) = marks.last() else {
        return exact(text).into_iter().collect();
    };
    let alike = marks.iter().filter(|(_, c)| *c == last).count();
    let decimal = || -> Option<Exact> {
        let (whole, part) = (&text[..at], &text[at + last.len_utf8()..]);
        if alike > 1 || !matches!(last, '.' | ',') {
            return None;
        }
        let mut groups = whole.split(mark);
        let first = groups.next()?;
        let whole = (marks.len() == 1 || first.len() <= 3 && groups.all(|g| g.len() == 3))
            .then(|| whole.replace(mark, ""))?;
        exact(&format!("{whole}.{part}"))
    };
    let mut sizes: Vec<Exact> = [decimal(), grouped()].into_iter().flatten().collect();
    sizes.dedup();
    sizes
}

#[derive(Clone, Copy)]
struct Place {
    page: u32,
    bbox: Rect,
}

impl Place {
    fn beside(&self, other: &Place) -> bool {
        self.page == other.page
            && self.bbox.overlap_y(&other.bbox) > 0.4 * self.bbox.h.min(other.bbox.h)
    }
}

/// A number as printed, and the sizes that it can mean.
struct Number {
    text: String,
    sizes: Vec<Exact>,
    place: Place,
}

/// The letters and digits of a page, the place of the word of each, and whether
/// a token begins there.
struct Text {
    page: u32,
    signs: Vec<char>,
    places: Vec<Rect>,
    starts: Vec<bool>,
}

/// What the pages show, ready to be searched.
struct Shown {
    numbers: Vec<Number>,
    texts: Vec<Text>,
}

impl Shown {
    fn of(pages: &[PageInput]) -> Self {
        let mut numbers = Vec::new();
        let mut texts = Vec::new();
        for page in pages {
            let words: Vec<&Word> = (page.words.iter())
                .filter(|word| !word.hidden && word.excluded.is_none())
                .collect();
            for (at, word) in words.iter().enumerate() {
                // French and other invoices write 1 234,56 with blanks.
                let mut text = word.text.trim().to_owned();
                let mut area = word.bbox;
                let mut end = at;
                loop {
                    let sizes = printed(&text);
                    if !sizes.is_empty() {
                        numbers.push(Number {
                            text: text.clone(),
                            sizes,
                            place: Place {
                                page: page.number,
                                bbox: area,
                            },
                        });
                    }
                    let Some(next) = words.get(end + 1).filter(|_| end < at + 4) else {
                        break;
                    };
                    let gap = next.bbox.x - area.right();
                    let digits = next.text.bytes().take_while(u8::is_ascii_digit).count();
                    if digits != 3
                        || !text.ends_with(|c: char| c.is_ascii_digit())
                        || !(-0.1 * word.size..=0.7 * word.size).contains(&gap)
                        || next.bbox.overlap_y(&area) < 0.5 * area.h
                    {
                        break;
                    }
                    text = format!("{text}\u{a0}{}", next.text.trim());
                    area = area.union(&next.bbox);
                    end += 1;
                }
            }
            let mut text = Text {
                page: page.number,
                signs: Vec::new(),
                places: Vec::new(),
                starts: Vec::new(),
            };
            for word in &words {
                let mut fresh = true;
                for c in word.text.chars() {
                    if !c.is_alphanumeric() {
                        fresh = true;
                        continue;
                    }
                    for c in c.to_lowercase() {
                        text.signs.push(c);
                        text.places.push(word.bbox);
                        text.starts.push(std::mem::take(&mut fresh));
                    }
                }
            }
            texts.push(text);
        }
        Shown { numbers, texts }
    }

    fn readable(&self) -> bool {
        self.texts.iter().any(|text| text.signs.len() >= 40)
    }

    /// Whole tokens with the same letters and digits, whatever stands between them.
    fn text(&self, wanted: &str) -> Option<Place> {
        let wanted: Vec<char> = (wanted.chars())
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        if wanted.is_empty() {
            return None;
        }
        self.texts.iter().find_map(|text| {
            let mut windows = text.signs.windows(wanted.len()).enumerate();
            let whole = |at: usize| text.starts.get(at).copied().unwrap_or(true);
            let (at, _) = windows
                .find(|(at, seen)| *seen == wanted && whole(*at) && whole(at + wanted.len()))?;
            let mut covered = text.places[at..at + wanted.len()].iter().copied();
            let first = covered.next()?;
            Some(Place {
                page: text.page,
                // A long name can run over two lines.
                bbox: covered.fold(first, |a, b| a.union(&b)),
            })
        })
    }

    fn sizes(&self, wanted: &str) -> Vec<Place> {
        let Some(size) = exact(wanted).map(Exact::abs) else {
            return Vec::new();
        };
        let equal = self.numbers.iter().filter(|n| n.sizes.contains(&size));
        equal.map(|number| number.place).collect()
    }

    fn date(&self, value: &str) -> Option<Place> {
        let mut parts = value.split('-');
        let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
        let short = |part: &str| part.trim_start_matches('0').to_owned();
        let (m, d, y) = (short(month), short(day), year.get(2..)?);
        let names = MONTHS.get(m.parse::<usize>().ok()?.checked_sub(1)?)?;
        let mut forms = vec![
            format!("{day}{month}{year}"),
            format!("{year}{month}{day}"),
            format!("{month}{day}{year}"),
            format!("{d}{m}{year}"),
            format!("{m}{d}{year}"),
            format!("{day}{month}{y}"),
            format!("{month}{day}{y}"),
        ];
        for name in names.split(' ') {
            for day in [day, &d] {
                forms.push(format!("{day}{name}{year}"));
                forms.push(format!("{day}de{name}de{year}"));
                forms.push(format!("{name}{day}{year}"));
            }
        }
        forms.iter().find_map(|form| self.text(form))
    }
}

/// Months in English, German, French, Spanish, Italian, Dutch, Portuguese and Polish.
const MONTHS: [&str; 12] = [
    "january januar janvier enero gennaio januari janeiro stycznia jan janv",
    "february februar février febrero febbraio februari fevereiro lutego feb févr",
    "march märz mars marzo maart março marca mar mrt",
    "april avril abril aprile kwietnia apr avr",
    "may mai mayo maggio mei maio maja",
    "june juni juin junio giugno junho czerwca jun",
    "july juli juillet julio luglio julho lipca jul juil",
    "august août agosto augustus sierpnia aug",
    "september septembre septiembre settembre setembro września sep sept",
    "october oktober octobre octubre ottobre outubro października oct okt",
    "november novembre noviembre novembro listopada nov",
    "december dezember décembre diciembre dicembre dezembro grudnia dec dez déc",
];

fn put(field: &mut Field, place: Option<Place>) {
    if let Some(field) = field {
        field.page = place.map(|place| place.page);
        field.bbox = place.map(|place| place.bbox);
    }
}

fn value(field: &Field) -> Option<&str> {
    field.as_ref().map(|field| field.value.as_str())
}

fn size(field: &Field) -> Option<Exact> {
    value(field).and_then(exact)
}

impl Invoice {
    /// Finds each value on the pages and notes the differences. Returns them as
    /// the reason for a review.
    pub fn compare(&mut self, pages: &[PageInput]) -> Option<String> {
        let shown = Shown::of(pages);
        let mut missing = Vec::new();
        let mut rows = Vec::new();
        if shown.readable() {
            rows = self.place(&shown, &mut missing);
        }
        let foreign = self.foreign(&shown, &rows);
        let differences = missing.into_iter().chain(foreign).chain(self.sums());
        let differences: Vec<String> = differences.collect();
        self.differences.clone_from(&differences);
        let more = differences.len().saturating_sub(3);
        let named = differences.iter().take(3).cloned();
        let named = named.chain((more > 0).then(|| format!("{more} more")));
        let named: Vec<String> = named.collect();
        (!named.is_empty()).then(|| {
            format!(
                "{} {}: {}",
                if pages.is_empty() {
                    "the sums of the invoice do not come out in"
                } else {
                    "the pages do not agree with the invoice data in"
                },
                self.file,
                named.join("; ")
            )
        })
    }

    /// Returns rows with the quantity and the price of a line, but not its amount.
    fn place(&mut self, shown: &Shown, missing: &mut Vec<String>) -> Vec<Place> {
        let mut lacks = |what: &str, field: &Field| {
            if let Some(field) = field.as_ref().filter(|field| field.page.is_none()) {
                missing.push(format!("no page shows the {what} {}", field.value));
            }
        };
        for party in [&mut self.seller, &mut self.buyer] {
            for field in [&mut party.name, &mut party.vat] {
                let place = value(field).and_then(|value| shown.text(value));
                put(field, place);
            }
        }
        for field in [&mut self.issued, &mut self.due] {
            let place = value(field).and_then(|value| shown.date(value));
            put(field, place);
        }
        let place = value(&self.number).and_then(|value| shown.text(value));
        put(&mut self.number, place);
        lacks("number", &self.number);

        // The amount of a line stands beside its other values.
        let mut used: Vec<Place> = Vec::new();
        let mut rows = Vec::new();
        for item in &mut self.lines {
            let name = value(&item.name).and_then(|name| shown.text(name));
            let others = [&item.quantity, &item.price, &item.tax_rate];
            let others = others.map(|field| value(field).map_or(Vec::new(), |v| shown.sizes(v)));
            let mut best: Option<(usize, Place)> = None;
            for place in value(&item.amount).map_or(Vec::new(), |v| shown.sizes(v)) {
                let taken = used
                    .iter()
                    .any(|u| u.page == place.page && u.bbox == place.bbox);
                let near = |other: &Place| other.beside(&place) && other.bbox != place.bbox;
                let agree = others.iter().filter(|them| them.iter().any(near)).count();
                let points = 2 * agree + usize::from(name.is_some_and(|name| near(&name)));
                let points = 2 * points + usize::from(!taken);
                if best.is_none_or(|(most, _)| points > most) {
                    best = Some((points, place));
                }
            }
            let place = best.map(|(_, place)| place);
            used.extend(place);
            // The amount can be printed wrong in its row and right in the total.
            let row = (best.is_none_or(|(points, _)| points < 2)).then(|| {
                let [quantity, price, _] = &others;
                let pair = |a: &Place| price.iter().any(|b| a.beside(b) && a.bbox != b.bbox);
                quantity.iter().copied().find(pair)
            });
            rows.extend(row.flatten());
            put(&mut item.name, name);
            put(&mut item.amount, place);
            for (field, them) in [&mut item.quantity, &mut item.price, &mut item.tax_rate]
                .into_iter()
                .zip(others)
            {
                // The nearest one: the number of the line can be the same number.
                let own = place.and_then(|place| {
                    let beside = |other: &&Place| other.beside(&place) && other.bbox != place.bbox;
                    let gap = |other: &&Place| (other.bbox.x - place.bbox.x).abs();
                    let near = them.iter().filter(beside);
                    near.min_by(|a, b| gap(a).total_cmp(&gap(b)))
                });
                put(field, own.copied());
            }
            if size(&item.amount) != Some(0) && !item.uncounted {
                let what = item.number.as_deref().unwrap_or("?");
                lacks(&format!("amount of line {what},"), &item.amount);
            }
        }
        for tax in &mut self.taxes {
            let last = |field: &Field| value(field).and_then(|v| shown.sizes(v).pop());
            for field in [&mut tax.amount, &mut tax.basis, &mut tax.rate] {
                let place = last(field);
                put(field, place);
            }
        }
        let totals = &mut self.totals;
        for (what, field) in [
            ("sum of the lines", &mut totals.lines),
            ("allowances", &mut totals.allowances),
            ("charges", &mut totals.charges),
            ("total without tax", &mut totals.net),
            ("tax", &mut totals.tax),
            ("total", &mut totals.gross),
            ("prepaid amount", &mut totals.prepaid),
            ("rounding", &mut totals.rounding),
            ("amount to pay", &mut totals.payable),
        ] {
            let place = value(field).and_then(|v| shown.sizes(v).pop());
            put(field, place);
            if matches!(
                what,
                "total without tax" | "tax" | "total" | "amount to pay"
            ) && size(field) != Some(0)
            {
                lacks(what, field);
            }
        }
        for account in &mut self.accounts {
            let place = shown.text(&account.value);
            let mut field = Some(std::mem::take(account));
            put(&mut field, place);
            lacks("bank account", &field);
            *account = field.unwrap_or_default();
        }
        rows
    }

    /// Amounts that the data do not have, printed under or above amounts of the
    /// data or in the row of a line. A total can be right in one place and wrong
    /// in another.
    fn foreign(&self, shown: &Shown, rows: &[Place]) -> Vec<String> {
        const BESIDE: f32 = 1.5;
        let totals = &self.totals;
        let own = [
            &totals.lines,
            &totals.net,
            &totals.tax,
            &totals.gross,
            &totals.payable,
        ];
        let lines = self.lines.iter().map(|line| &line.amount);
        let placed: Vec<(u32, Rect)> = (lines.chain(own).flatten())
            .filter_map(|field| Some((field.page?, field.bbox?)))
            .collect();
        let mut known: Vec<Exact> = self.numbers.iter().filter_map(|n| exact(n)).collect();
        // A long invoice carries the sum so far to the next page.
        let mut sum = 0;
        for line in self.lines.iter().filter(|line| !line.uncounted) {
            sum += size(&line.amount).unwrap_or(0);
            known.push(sum);
        }
        // Many invoices print the amounts of the lines with tax as well.
        let lines = self.lines.iter();
        let taxed = lines
            .flat_map(|line| [&line.amount, &line.price].map(|field| (field, &line.tax_rate, 1)))
            .chain(self.taxes.iter().map(|tax| (&tax.basis, &tax.rate, 0)));
        for (amount, rate, slack) in taxed {
            let (Some(amount), Some(rate)) = (size(amount), size(rate)) else {
                continue;
            };
            let tax = amount * rate / (100 * ONE);
            for value in [tax, amount + tax] {
                let cents = (value + CENT / 2).div_euclid(CENT);
                known.extend((cents - slack..=cents + slack).map(|cents| cents * CENT));
            }
        }
        let known: std::collections::BTreeSet<Exact> = known.into_iter().map(Exact::abs).collect();
        let is_known = |number: &&Number| number.sizes.iter().any(|size| known.contains(size));
        let mut found: Vec<(&Number, String)> = Vec::new();
        for number in &shown.numbers {
            let (page, bbox) = (number.place.page, number.place.bbox);
            let digits = number.text.trim_end_matches(|c: char| !c.is_ascii_digit());
            let mut last = digits.chars().rev();
            let cents = last.by_ref().take_while(char::is_ascii_digit).count() == 2;
            let mark = digits.chars().rev().nth(2);
            if !cents || !matches!(mark, Some('.' | ',')) || is_known(&number) {
                continue;
            }
            let same = |other: &Rect| {
                (other.right() - bbox.right()).abs() <= BESIDE
                    && other.overlap_y(&bbox) > 0.5 * bbox.h.min(other.h)
            };
            let mut column: Vec<f32> = placed
                .iter()
                .filter(|(on, other)| {
                    *on == page && (other.right() - bbox.right()).abs() <= BESIDE && !same(other)
                })
                .map(|(_, other)| other.y)
                .collect();
            column.sort_by(f32::total_cmp);
            column.dedup();
            // 1 234,56 ends like 234,56.
            let part = (shown.numbers.iter())
                .any(|n| n.place.page == page && same(&n.place.bbox) && is_known(&n));
            let of_line = rows.iter().any(|row| row.beside(&number.place));
            if column.len() < 2 && !of_line || part {
                continue;
            }
            let text = number.text.trim_matches(|c: char| !c.is_ascii_digit());
            match found
                .iter_mut()
                .find(|(n, _)| n.place.page == page && same(&n.place.bbox))
            {
                Some((_, known)) if known.len() >= text.len() => {}
                Some(entry) => *entry = (number, text.to_owned()),
                None => found.push((number, text.to_owned())),
            }
        }
        found
            .into_iter()
            .map(|(number, text)| {
                format!(
                    "page {} shows {text} among the amounts, which the data do not have",
                    number.place.page
                )
            })
            .collect()
    }

    /// The sums that EN 16931 demands.
    fn sums(&self) -> Vec<String> {
        let totals = &self.totals;
        let or = |field: &Field| size(field).unwrap_or(0);
        let counted = self.lines.iter().filter(|line| !line.uncounted);
        let lines: Option<Exact> = counted.map(|line| size(&line.amount)).sum();
        let lines = lines.filter(|_| !self.lines.is_empty());
        let net = or(&totals.lines) - or(&totals.allowances) + or(&totals.charges);
        let net = totals.lines.is_some().then_some(net);
        let gross = size(&totals.net).map(|net| net + or(&totals.tax));
        let payable = or(&totals.gross) - or(&totals.prepaid) + or(&totals.rounding);
        let payable = totals.gross.is_some().then_some(payable);
        let each = CENT * self.lines.len().max(1) as Exact;
        [
            ("the amounts of the lines", lines, &totals.lines, each),
            ("the total without tax", net, &totals.net, CENT),
            ("the total", gross, &totals.gross, CENT),
            ("the amount to pay", payable, &totals.payable, CENT),
        ]
        .into_iter()
        .filter_map(|(what, sum, stated, slack)| {
            let (sum, field) = (sum?, value(stated)?);
            ((sum - exact(field)?).abs() > slack).then(|| {
                let below = if sum < 0 { "-" } else { "" };
                let cents = (sum.abs() + CENT / 2) / CENT;
                format!(
                    "{what} in the data come to {below}{}.{:02}, not to {field}",
                    cents / 100,
                    cents % 100
                )
            })
        })
        .collect()
    }
}

#[test]
fn a_printed_number_keeps_every_meaning_that_its_marks_allow() {
    let is = |text: &str, sizes: &[&str]| {
        let sizes: Vec<Exact> = sizes.iter().filter_map(|size| exact(size)).collect();
        assert_eq!(printed(text), sizes, "{text}");
    };
    is("529,87", &["529.87"]);
    is("€1.234,56", &["1234.56"]);
    is("1\u{a0}234,56", &["1234.56"]);
    is("1’234.50", &["1234.5"]);
    is("1,234", &["1.234", "1234"]);
    is("1.234.567", &["1234567"]);
    is("-60.0000", &["60"]);
    is("12/2026", &[]);
    is("1.23.4", &[]);
    assert_eq!(exact("60.0000"), exact("60"));
    assert_eq!(exact("1e3"), None);
}
