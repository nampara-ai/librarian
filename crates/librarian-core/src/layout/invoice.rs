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

    fn holds(&self, other: &Place) -> bool {
        self.beside(other)
            && self.bbox.x <= other.bbox.x + 1.0
            && self.bbox.right() >= other.bbox.right() - 1.0
    }
}

/// A number as printed, and the sizes that it can mean.
struct Number {
    text: String,
    sizes: Vec<Exact>,
    place: Place,
    /// The words before it on its row.
    label: Vec<String>,
    /// What they say that it is.
    role: Option<Role>,
    /// Two decimals or a sign of a currency.
    amount: bool,
}

/// A total of an invoice.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    Net,
    Tax,
    Gross,
    Payable,
}

impl Role {
    fn name(self) -> &'static str {
        [NET, TAX, GROSS, PAYABLE][self as usize]
    }

    /// The total that a label names, in the languages of `MONTHS`. A label that
    /// can be read in two ways names none.
    fn named(label: &[String]) -> Option<Self> {
        let is = |words: &str| {
            (label.iter()).any(|word| words.split(' ').any(|known| known == word.as_str()))
        };
        let has = |part: &str| label.iter().any(|word| word.contains(part));
        if is(
            "discount remise rabatt skonto descuento sconto korting desconto rabat shipping \
              versand port paid prepaid gezahlt bezahlt verse paye pagado pagato betaald \
              anzahlung vorauszahlung acompte anticipo acconto rounding rundung arrondi",
        ) {
            return None;
        }
        if is("payer pagar pagare payable due zahlbetrag zahlen bezahlen betalen zaplaty")
            || has("zahlend")
        {
            return Some(Role::Payable);
        }
        let tax = is("vat tva mwst ust iva btw tax taxes moms") || has("steuer");
        let total = is(
            "total totale totaal gesamt gesamtbetrag gesamtsumme summe betrag montant \
                        importe amount razem suma",
        ) || has("rechnungsbetrag");
        let with = is(
            "incl inkl included including inclusive inclusief inklusive ttc incluido incluida inclusa \
                       compresa comprise",
        );
        let without = is("excl exkl excluding exclusive exclusief ht hors ohne sin esclusa");
        let net = is(
            "net neto subtotal subtotale subtotaal imponibile imponible zwischensumme \
                      zwischentotal taxable basis base bemessungsgrundlage",
        ) || has("netto");
        match (net || without, tax, with || has("brutto")) {
            (true, false, false) => Some(Role::Net),
            (true, true, false) if without || is("taxable basis base") => Some(Role::Net),
            (false, true, false) => Some(Role::Tax),
            (false, false, true) => Some(Role::Gross),
            (false, true, true) if total => Some(Role::Gross),
            (false, false, false)
                if is("grand gesamtbetrag endbetrag") || has("rechnungsbetrag") =>
            {
                Some(Role::Gross)
            }
            _ => None,
        }
    }
}

/// Lower-case words of letters, without accents.
fn plain(text: &str) -> impl Iterator<Item = String> {
    let words = text.split(|c: char| !c.is_alphabetic());
    words.filter(|word| !word.is_empty()).map(|word| {
        let letters = word.chars().flat_map(char::to_lowercase);
        let bare = letters.map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'ą' => 'a',
            'ç' | 'ć' => 'c',
            'è' | 'é' | 'ê' | 'ë' | 'ę' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ł' => 'l',
            'ñ' | 'ń' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ź' | 'ż' => 'z',
            other => other,
        });
        bare.collect()
    })
}

const CURRENCIES: &str = "eur usd gbp chf pln sek nok dkk czk huf ron";

fn currency(text: &str) -> bool {
    text.contains(['€', '$', '£'])
        || plain(text).any(|word| CURRENCIES.split(' ').any(|known| known == word))
}

/// Two decimals after a point or a comma.
fn has_cents(text: &str) -> bool {
    let digits = text.trim_end_matches(|c: char| !c.is_ascii_digit());
    let cents = digits
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .count();
    cents == 2 && matches!(digits.chars().rev().nth(2), Some('.' | ','))
}

/// The words before an amount on its row, up to a gap between two columns or
/// to another amount.
fn label(words: &[&Word], area: &Rect) -> Vec<String> {
    let mut row: Vec<&&Word> = (words.iter())
        .filter(|word| {
            word.bbox.right() <= area.x + 1.0
                && word.bbox.overlap_y(area) > 0.4 * area.h.min(word.bbox.h)
        })
        .collect();
    row.sort_by(|a, b| b.bbox.x.total_cmp(&a.bbox.x));
    let mut found: Vec<String> = Vec::new();
    let mut edge = area.x;
    for word in row {
        let gap = edge - word.bbox.right();
        let wide = !found.is_empty() && gap > 1.5 * word.size;
        if wide || has_cents(&word.text) || dated(&word.text) {
            break;
        }
        edge = word.bbox.x;
        if !currency(&word.text) {
            found.extend(plain(&word.text));
        }
    }
    found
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
struct Shown<'a> {
    words: Vec<(u32, Vec<&'a Word>)>,
    numbers: Vec<Number>,
    texts: Vec<Text>,
    /// Two dates with a word such as "to" between them.
    periods: Vec<Place>,
    /// Dates in digits that the page calls the date of the invoice.
    dated: Vec<(String, Place)>,
}

impl<'a> Shown<'a> {
    fn of(pages: &'a [PageInput]) -> Self {
        let mut all = Vec::new();
        let (mut periods, mut printed_dates) = (Vec::new(), Vec::new());
        let mut numbers: Vec<Number> = Vec::new();
        let mut texts = Vec::new();
        for page in pages {
            let words: Vec<&'a Word> = (page.words.iter())
                .filter(|word| !word.hidden && word.excluded.is_none())
                .collect();
            let before = numbers.len();
            for (at, word) in words.iter().enumerate() {
                // French and other invoices write 1 234,56 with blanks.
                let mut text = word.text.trim().to_owned();
                let mut area = word.bbox;
                let mut end = at;
                loop {
                    let sizes = printed(&text);
                    let next = words.get(end + 1);
                    let near = next.filter(|next| {
                        (-0.1 * word.size..=1.5 * word.size).contains(&(next.bbox.x - area.right()))
                            && next.bbox.overlap_y(&area) > 0.5 * area.h
                    });
                    let share =
                        text.contains('%') || near.is_some_and(|next| next.text.starts_with('%'));
                    if !sizes.is_empty() && !share {
                        let before = at.checked_sub(1).map(|at| words[at]);
                        let marked = [before, near.copied()].into_iter().flatten();
                        let marked = marked.chain([*word]).any(|word| currency(&word.text));
                        let label = label(&words, &area);
                        numbers.push(Number {
                            sizes,
                            place: Place {
                                page: page.number,
                                bbox: area,
                            },
                            role: Role::named(&label),
                            label,
                            amount: has_cents(&text) || marked,
                            text: text.clone(),
                        });
                    }
                    let Some(next) = next.filter(|_| end < at + 4) else {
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
            // In "VAT 100.00 20.00" the label belongs to the last amount.
            let bare: Vec<Rect> = (numbers[before..].iter())
                .filter(|number| number.amount && number.label.is_empty())
                .map(|number| number.place.bbox)
                .collect();
            for number in &mut numbers[before..] {
                let own = number.place.bbox;
                let follows = |other: &Rect| {
                    other.x >= own.right() && other.overlap_y(&own) > 0.4 * own.h.min(other.h)
                };
                if bare.iter().any(follows) {
                    number.role = None;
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
            let on = |bbox: Rect| Place {
                page: page.number,
                bbox,
            };
            let shown = dates(&words);
            let whole = |range: std::ops::Range<usize>| {
                let area = words[range].iter().map(|word| word.bbox);
                on(area.reduce(|a, b| a.union(&b)).unwrap_or_default())
            };
            for (index, range) in shown.iter().enumerate() {
                let text = words[range.clone()].iter().map(|word| word.text.as_str());
                let text = text.collect::<Vec<_>>().join(" ");
                printed_dates.push((text, whole(range.clone())));
                let Some(at) = range.start.checked_sub(1) else {
                    continue;
                };
                let between = words[at].text.trim_matches(['.', ',']).to_lowercase();
                if !BETWEEN.split(' ').any(|known| known == between) {
                    continue;
                }
                // The first date can lack its year or its month.
                let near = words[at.saturating_sub(3)..at].iter().rev();
                let near = near.take_while(|word| day(&word.text) || month(&word.text));
                let first = match index.checked_sub(1).map(|index| &shown[index]) {
                    Some(first) if first.end == at => first.start,
                    _ => at - near.count(),
                };
                if first < at {
                    periods.push(whole(first..range.end));
                }
            }
            all.push((page.number, words));
        }
        let mut shown = Shown {
            words: all,
            numbers,
            texts,
            periods,
            dated: Vec::new(),
        };
        shown.dated = (printed_dates.into_iter())
            .filter(|(_, place)| shown.of_issue(place) == Some(true))
            .collect();
        shown
    }

    /// Whether the words before a date call it the date of the invoice, or that
    /// of something else.
    fn of_issue(&self, place: &Place) -> Option<bool> {
        if self.periods.iter().any(|period| period.holds(place)) {
            return Some(false);
        }
        let (_, words) = self.words.iter().find(|(page, _)| *page == place.page)?;
        let label: Vec<String> = (label(words, &place.bbox).into_iter())
            .take_while(|word| !month(word))
            .collect();
        let is = |words: &str| {
            (label.iter()).any(|word| words.split(' ').any(|known| known == word.as_str()))
        };
        let part = |part: &&str| label.iter().any(|word| word.contains(part));
        let other = is(OTHER_DATES) || ["liefer", "leistung", "bestell", "zahl"].iter().any(part);
        let before = label.first().map(String::as_str);
        match other {
            _ if is(DATES_OF_ISSUE) => Some(true),
            true => Some(false),
            false if is("date datum fecha data dated") || matches!(before, Some("le" | "vom")) => {
                Some(true)
            }
            false => None,
        }
    }

    fn readable(&self) -> bool {
        self.texts.iter().any(|text| text.signs.len() >= 40)
    }

    /// Whole tokens with the same letters and digits, whatever stands between them.
    fn text(&self, wanted: &str) -> Option<Place> {
        self.all(wanted).into_iter().next()
    }

    fn all(&self, wanted: &str) -> Vec<Place> {
        let wanted: Vec<char> = (wanted.chars())
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        if wanted.is_empty() {
            return Vec::new();
        }
        let mut found = Vec::new();
        for text in &self.texts {
            for (at, seen) in text.signs.windows(wanted.len()).enumerate() {
                if seen == wanted && text.whole(at) && text.whole(at + wanted.len()) {
                    found.push(text.place(at..at + wanted.len()));
                }
            }
        }
        found
    }

    /// The longest part of a name that a page shows, if it is at least half of
    /// it. Data and page differ in titles and legal forms.
    fn name(&self, name: &str) -> Option<Place> {
        let signs = |word: &&str| word.chars().filter(|c| c.is_alphanumeric()).count();
        let words: Vec<&str> = name.split_whitespace().filter(|w| signs(w) > 0).collect();
        let whole: usize = words.iter().map(signs).sum();
        (1..=words.len()).rev().find_map(|count| {
            words.windows(count).find_map(|part| {
                let long = part.iter().map(signs).sum::<usize>();
                (2 * long >= whole && (long >= 4 || long == whole))
                    .then(|| self.text(&part.join(" ")))?
            })
        })
    }

    /// Whether a page shows one of the longer words of a name.
    fn hints(&self, name: &str) -> bool {
        let mut words = plain(name)
            .filter(|word| word.chars().count() >= 4)
            .peekable();
        words.peek().is_none()
            || words.any(|word| {
                self.texts.iter().any(|text| {
                    let bare = |sign: &char| plain(&sign.to_string()).next();
                    let letters: Vec<char> = word.chars().collect();
                    text.signs.windows(letters.len()).any(|seen| {
                        (seen.iter().zip(&letters))
                            .all(|(a, b)| a == b || bare(a).is_some_and(|a| a.starts_with(*b)))
                    })
                })
            })
    }

    /// Another number for value-added tax of the same country and form.
    fn other_vat(&self, wanted: &str, known: &[&str]) -> Option<(u32, String)> {
        let folded = |text: &str| -> Vec<char> {
            let signs = text.chars().filter(|c| c.is_alphanumeric());
            signs.flat_map(char::to_lowercase).collect()
        };
        let (wanted, known) = (folded(wanted), known.iter().map(|vat| folded(vat)));
        let known: Vec<Vec<char>> = known.collect();
        if wanted.len() < 8 || !wanted[..2].iter().all(|c| c.is_alphabetic()) {
            return None;
        }
        self.texts.iter().find_map(|text| {
            let mut windows = text.signs.windows(wanted.len()).enumerate();
            let (at, _) = windows.find(|(at, seen)| {
                seen[..2] == wanted[..2]
                    && (seen.iter().zip(&wanted)).all(|(a, b)| a.is_numeric() == b.is_numeric())
                    && text.whole(*at)
                    && text.whole(at + wanted.len())
                    && !known.iter().any(|known| known == seen)
            })?;
            let shown = text.signs[at..at + wanted.len()].iter();
            Some((text.page, shown.flat_map(|c| c.to_uppercase()).collect()))
        })
    }

    /// The last place that shows a total and does not call it something else.
    fn total(&self, field: &Field, role: Role, totals: &Totals) -> Option<Place> {
        let wanted = size(field)?.abs();
        let rank = |number: &&Number| match number.role {
            None => 1,
            Some(shown) if shown == role => 3,
            Some(Role::Gross | Role::Payable) if matches!(role, Role::Gross | Role::Payable) => 2,
            Some(shown) => {
                usize::from(size(totals.of(shown)).is_some_and(|size| size.abs() == wanted))
            }
        };
        let equal = (self.numbers.iter()).filter(|number| number.sizes.contains(&wanted));
        let best = equal.filter(|number| rank(number) > 0).max_by_key(rank)?;
        Some(best.place)
    }

    fn sizes(&self, wanted: &str) -> Vec<Place> {
        let Some(size) = exact(wanted).map(Exact::abs) else {
            return Vec::new();
        };
        let equal = self.numbers.iter().filter(|n| n.sizes.contains(&size));
        equal.map(|number| number.place).collect()
    }

    /// The places of a date. The two dates of a period are left out.
    fn date(&self, value: &str) -> Vec<Place> {
        Self::forms(value)
            .unwrap_or_default()
            .iter()
            .flat_map(|form| self.all(form))
            .filter(|place| !self.periods.iter().any(|period| period.holds(place)))
            .collect()
    }

    fn forms(value: &str) -> Option<Vec<String>> {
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
        Some(forms)
    }
}

impl Text {
    fn whole(&self, at: usize) -> bool {
        self.starts.get(at).copied().unwrap_or(true)
    }

    fn place(&self, range: std::ops::Range<usize>) -> Place {
        // A long name can run over two lines.
        let area = self.places[range].iter().copied();
        Place {
            page: self.page,
            bbox: area.reduce(|a, b| a.union(&b)).unwrap_or_default(),
        }
    }
}

/// Words between the two dates of a period.
const BETWEEN: &str = "to until till bis au al a hasta tot t/m do ate até - – —";
const DATES_OF_ISSUE: &str = "rechnungsdatum belegdatum ausstellungsdatum factuurdatum \
                              fakturadatum issued issue emission emision emissione";
const OTHER_DATES: &str = "due echeance fallig faellig livraison delivery delivered shipping \
                           shipped vencimiento entrega scadenza consegna vervaldatum \
                           vervaldag leverdatum order ordered commande pedido ordine paiement \
                           payment pago pagamento service period periode periodo print printed \
                           contract contrat vertrag birth naissance";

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

const NET: &str = "total without tax";
const TAX: &str = "tax";
const GROSS: &str = "total";
const PAYABLE: &str = "amount to pay";

impl Totals {
    fn of(&self, role: Role) -> &Field {
        match role {
            Role::Net => &self.net,
            Role::Tax => &self.tax,
            Role::Gross => &self.gross,
            Role::Payable => &self.payable,
        }
    }
}

/// Whether a word is a date in digits.
fn dated(text: &str) -> bool {
    let text = text.trim_matches(|c: char| !c.is_ascii_digit());
    let parts: Vec<&str> = text.split(['.', '/', '-']).collect();
    let [a, b, c] = parts[..] else {
        return false;
    };
    let short = |part: &str| part.len() == 2 && part.parse::<u8>().is_ok();
    day(b) && (day(a) && (year(c) || short(c)) || year(a) && day(c))
}

fn day(text: &str) -> bool {
    let digits = text.trim_end_matches(|c: char| !c.is_ascii_digit());
    let after = &text[digits.len()..];
    (1..=2).contains(&digits.len())
        && matches!(
            after,
            "" | "." | "," | "er" | "º" | "st" | "nd" | "rd" | "th" | "st," | "nd," | "rd," | "th,"
        )
        && digits.parse().is_ok_and(|day: u8| (1..=31).contains(&day))
}

fn month(text: &str) -> bool {
    let text = text.trim_end_matches(['.', ',']);
    text.starts_with(char::is_alphabetic) && {
        let known = |name: &str| name == text.to_lowercase() || plain(name).eq(plain(text));
        MONTHS.iter().any(|names| names.split(' ').any(known))
    }
}

fn year(text: &str) -> bool {
    let text = text.trim_end_matches(['.', ',']);
    text.len() == 4 && text.starts_with("20") && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The dates among the words, in digits or with the name of the month.
fn dates(words: &[&Word]) -> Vec<std::ops::Range<usize>> {
    let text = |at: usize| words.get(at).map_or("", |word| word.text.as_str());
    let mut found = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let of = usize::from(text(at + 1) == "de");
        let long = if dated(text(at)) {
            1
        } else if day(text(at)) && month(text(at + 1 + of)) && year(text(at + 2 + 2 * of)) {
            3 + 2 * of
        } else if month(text(at)) && day(text(at + 1)) && year(text(at + 2)) {
            3
        } else {
            0
        };
        if long > 0 {
            found.push(at..at + long);
        }
        at += long.max(1);
    }
    found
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
        let mislabelled = self.mislabelled(&shown, &rows);
        // What the page shows in place of a value says more than that it is missing.
        // The total and the amount to pay are often the same.
        let told: Vec<String> = (mislabelled.iter())
            .filter_map(|(number, _)| {
                let role = number.role?;
                let stated = value(self.totals.of(role))?;
                let both = [Role::Gross, Role::Payable];
                let alike = (both.into_iter()).filter(|other| {
                    both.contains(&role) && value(self.totals.of(*other)) == Some(stated)
                });
                let names = alike.chain([role]).map(|role| role.name());
                Some(
                    names
                        .map(|name| format!("no page shows the {name} {stated}"))
                        .collect::<Vec<_>>(),
                )
            })
            .flatten()
            .collect();
        missing.retain(|entry| !told.contains(entry));
        let named: Vec<Place> = mislabelled.iter().map(|(number, _)| number.place).collect();
        let mislabelled = mislabelled.into_iter().map(|(_, entry)| entry);
        let foreign = self.foreign(&shown, &rows, &named);
        let differences = missing.into_iter().chain(mislabelled).chain(foreign);
        let differences = differences.chain(self.sums());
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
        let stated = self.totals.clone();
        let totals = &mut self.totals;
        for field in [
            &mut totals.allowances,
            &mut totals.charges,
            &mut totals.prepaid,
            &mut totals.rounding,
        ] {
            let place = value(field).and_then(|v| shown.sizes(v).pop());
            put(field, place);
        }
        for (what, role, field) in [
            ("", Role::Net, &mut totals.lines),
            (NET, Role::Net, &mut totals.net),
            (TAX, Role::Tax, &mut totals.tax),
            (GROSS, Role::Gross, &mut totals.gross),
            (PAYABLE, Role::Payable, &mut totals.payable),
        ] {
            let place = shown.total(field, role, &stated);
            put(field, place);
            if !what.is_empty() && size(field) != Some(0) {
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
        self.head(shown, missing);
        rows
    }

    /// The parties and the dates.
    fn head(&mut self, shown: &Shown, missing: &mut Vec<String>) {
        let known: Vec<String> = [&self.seller.vat, &self.buyer.vat]
            .into_iter()
            .filter_map(|vat| value(vat).map(str::to_owned))
            .collect();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        for (who, party) in [("seller", &mut self.seller), ("buyer", &mut self.buyer)] {
            let place = value(&party.name).and_then(|name| shown.name(name));
            put(&mut party.name, place);
            if let Some(name) = value(&party.name)
                && place.is_none()
                && !shown.hints(name)
            {
                missing.push(format!("no page names the {who} {name}"));
            }
            let place = value(&party.vat).and_then(|vat| shown.text(vat));
            put(&mut party.vat, place);
            if let Some(vat) = value(&party.vat).filter(|_| place.is_none())
                && let Some((page, other)) = shown.other_vat(vat, &known)
            {
                missing.push(format!(
                    "page {page} shows the tax number {other}, the data have {vat} for the {who}"
                ));
            }
            let mut lines = party
                .address
                .iter()
                .filter(|line| line.chars().count() >= 4);
            let some = lines.clone().next().is_some();
            if some && !lines.any(|line| shown.text(line).is_some()) {
                let address = party.address.join(", ");
                missing.push(format!("no page shows the address of the {who}, {address}"));
            }
        }
        let first = |places: Vec<Place>, rank: &dyn Fn(&Place) -> usize| {
            // The first of the best.
            let mut best: Option<Place> = None;
            for place in places {
                if best.is_none_or(|best| rank(&place) > rank(&best)) {
                    best = Some(place);
                }
            }
            best
        };
        if let Some(issued) = value(&self.issued).map(str::to_owned) {
            let mut places = shown.date(&issued);
            places.retain(|place| shown.of_issue(place) != Some(false));
            let named = |place: &Place| usize::from(shown.of_issue(place) == Some(true));
            let mut place = first(places, &named);
            if place.is_none_or(|place| named(&place) == 0)
                && let Some((other, on)) = shown.dated.first()
            {
                let other = other.trim_matches([',', '.', ':', ';', '(', ')']);
                missing.push(format!(
                    "page {} shows the date {other} for the invoice, the data have {issued}",
                    on.page
                ));
                place = None;
            }
            put(&mut self.issued, place);
        }
        let due = value(&self.due).map(|due| shown.date(due));
        let later = |place: &Place| usize::from(shown.of_issue(place) == Some(false));
        let place = first(due.unwrap_or_default(), &later);
        put(&mut self.due, place);
    }

    /// Amounts that the page calls one of the totals, with another value than
    /// the data have for it.
    fn mislabelled<'s>(&self, shown: &'s Shown, rows: &[Place]) -> Vec<(&'s Number, String)> {
        let totals = &self.totals;
        let mut accepted = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        accepted[Role::Net as usize].extend([size(&totals.net), size(&totals.lines)]);
        accepted[Role::Tax as usize].push(size(&totals.tax));
        for role in [Role::Gross, Role::Payable] {
            accepted[role as usize].extend([size(&totals.gross), size(&totals.payable)]);
        }
        for tax in &self.taxes {
            let (basis, amount) = (size(&tax.basis), size(&tax.amount));
            accepted[Role::Net as usize].push(basis);
            accepted[Role::Tax as usize].push(amount);
            accepted[Role::Gross as usize].push(basis.zip(amount).map(|(a, b)| a + b));
        }
        // Sums of some lines, which a page or a section can end with.
        let lines: Vec<Exact> = (self.lines.iter().filter(|line| !line.uncounted))
            .filter_map(|line| size(&line.amount))
            .collect();
        for from in 0..lines.len().min(200) {
            let sums = lines[from..].iter().take(200).scan(0, |sum, line| {
                *sum += line;
                Some(Some(*sum))
            });
            accepted[Role::Net as usize].extend(sums);
        }
        let own: Vec<Exact> = [&totals.net, &totals.tax, &totals.gross, &totals.payable]
            .into_iter()
            .filter_map(|field| Some(size(field)?.abs()))
            .collect();
        let all: Vec<Exact> = (self.numbers.iter())
            .filter_map(|number| Some(exact(number)?.abs()))
            .collect();
        let of_line = |place: &Place| {
            let amounts = self.lines.iter().filter_map(|line| line.amount.as_ref());
            let mut amounts = amounts.filter_map(|amount| {
                Some(Place {
                    page: amount.page?,
                    bbox: amount.bbox?,
                })
            });
            rows.iter().any(|row| row.beside(place)) || amounts.any(|line| line.beside(place))
        };
        let ends =
            |a: &Place, b: &Place| a.beside(b) && (a.bbox.right() - b.bbox.right()).abs() < 0.5;
        let mut found: Vec<(&Number, String)> = Vec::new();
        for number in shown.numbers.iter().filter(|number| number.amount) {
            let Some(role) = number.role else {
                continue;
            };
            let Some(stated) = value(totals.of(role)) else {
                continue;
            };
            // 1 234,56 ends like 234,56.
            let fits = shown.numbers.iter().any(|other| {
                ends(&other.place, &number.place)
                    && other.sizes.iter().any(|size| {
                        let mut same = accepted[role as usize].iter().flatten();
                        same.any(|own| own.abs() == *size)
                            || all.contains(size) && !own.contains(size)
                    })
            });
            if fits || of_line(&number.place) {
                continue;
            }
            let what = role.name();
            let text = number.text.trim_matches(|c: char| !c.is_ascii_digit());
            let entry = format!(
                "page {} shows {text} for the {what}, the data have {stated}",
                number.place.page
            );
            match found
                .iter_mut()
                .find(|(known, _)| ends(&known.place, &number.place))
            {
                Some((known, _)) if known.text.len() >= number.text.len() => {}
                Some(known) => *known = (number, entry),
                None => found.push((number, entry)),
            }
        }
        found
    }

    /// Amounts that the data do not have, printed under or above amounts of the
    /// data or in the row of a line. A total can be right in one place and wrong
    /// in another.
    fn foreign(&self, shown: &Shown, rows: &[Place], named: &[Place]) -> Vec<String> {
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
            if !has_cents(&number.text) || is_known(&number) {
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
            let known = named
                .iter()
                .any(|named| named.page == page && same(&named.bbox));
            if column.len() < 2 && !of_line || part || known {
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

#[test]
fn a_label_says_which_total_an_amount_is() {
    let is = |label: &str, role: Option<Role>| {
        let label: Vec<String> = plain(label).collect();
        assert_eq!(Role::named(&label), role, "{label:?}");
    };
    for label in [
        "Total net HT",
        "Summe netto",
        "Net amount",
        "Subtotal (excl. VAT)",
        "Base imponible",
        "Taxable amount VAT 21%",
        "Zwischensumme ohne MwSt.",
    ] {
        is(label, Some(Role::Net));
    }
    for label in [
        "TVA 20%",
        "zzgl. 19% MwSt.",
        "Umsatzsteuer",
        "VAT",
        "IVA 21 %",
    ] {
        is(label, Some(Role::Tax));
    }
    for label in [
        "Total TTC :",
        "Gesamtbetrag",
        "Total incl. VAT",
        "Totaal inclusief btw",
    ] {
        is(label, Some(Role::Gross));
    }
    for label in ["Net à payer", "Amount due", "Zu bezahlen", "Total a pagar"] {
        is(label, Some(Role::Payable));
    }
    // Words that leave more than one meaning name none.
    for label in [
        "Total",
        "Montant",
        "Rabatt netto",
        "Bereits gezahlt",
        "VAT included",
    ] {
        is(label, None);
    }
}
