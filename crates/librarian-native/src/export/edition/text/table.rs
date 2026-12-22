//! Spoken table headings use the printed scale and number exactly as given.
use scraper::ElementRef;
use std::{collections::BTreeMap, ops::Range};

pub(super) struct Header {
    columns: Range<usize>,
    pub original: String,
    pub name: String,
    pub marker: Option<String>,
    unit: Option<String>,
}

impl Header {
    pub fn new(
        columns: Range<usize>,
        cell: ElementRef<'_>,
        text: &str,
        notes: &PrintedNotes,
    ) -> Self {
        let mut name = text;
        let mut marker = None;
        // A raised numeral on its own can also be an exponent. Say what the
        // typography shows unless the document identifies a note.
        if let Some(last) = cell
            .children()
            .filter(|n| n.value().as_text().is_none_or(|s| !s.trim().is_empty()))
            .last()
            .and_then(ElementRef::wrap)
            && last.value().name() == "sup"
            && last.child_elements().next().is_none()
        {
            let digits = last.text().collect::<String>();
            if let Ok(n) = digits.trim().parse::<u32>()
                && let Some(label) = name.strip_suffix(digits.trim())
            {
                if notes.defined.contains_key(&n) {
                    name = label.trim_end();
                    marker = Some(format!("note {n}"));
                } else {
                    return Self {
                        columns,
                        original: text.into(),
                        name: format!("{} superscript {n}", label.trim_end()),
                        marker: None,
                        unit: None,
                    };
                }
            }
        } else if let Some((label, n)) = notes.labels.get(text) {
            name = label;
            marker = Some(format!("note {n}"));
        }
        let (label, unit) = split_unit(name);
        Self {
            columns,
            original: text.into(),
            name: label.into(),
            marker,
            unit,
        }
    }
}

/// Numbered notes flattened by PDF extraction: accept only the adjacent note
/// block, with consecutive markers and independent corroborating header names.
#[derive(Default)]
pub(super) struct PrintedNotes {
    defined: BTreeMap<u32, String>,
    labels: BTreeMap<String, (String, u32)>,
}

impl PrintedNotes {
    pub fn following(table: ElementRef<'_>) -> Self {
        let mut notes = Self::default();
        for p in table
            .next_siblings()
            .filter_map(ElementRef::wrap)
            .take_while(|e| e.value().name() == "p")
        {
            let text = p.text().collect::<String>();
            let tokens: Vec<_> = text.split_whitespace().collect();
            let mut next = notes.defined.len() as u32 + 1;
            if tokens
                .first()
                .and_then(|s| s.trim_end_matches('.').parse::<u32>().ok())
                != Some(next)
            {
                break;
            }
            let mut start = 1;
            for (i, word) in tokens.iter().enumerate().skip(1) {
                if word.trim_end_matches('.').parse::<u32>().ok() == next.checked_add(1)
                    && tokens[i - 1].ends_with(['.', '!', '?'])
                    && i > start
                {
                    notes.defined.insert(next, tokens[start..i].join(" "));
                    next += 1;
                    start = i + 1;
                }
            }
            if start < tokens.len() {
                notes.defined.insert(next, tokens[start..].join(" "));
            }
        }
        if notes.defined.len() < 2 {
            return notes;
        }
        let mut corroborated = false;
        let mut label_counts = BTreeMap::new();
        for cell in table
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|e| e.value().name() == "th")
        {
            let text = cell
                .text()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let Some((label, digits)) = text.rsplit_once(' ') else {
                continue;
            };
            let Ok(n) = digits.parse::<u32>() else {
                continue;
            };
            let Some(note) = notes.defined.get(&n) else {
                continue;
            };
            let mut a = label.split_whitespace();
            let mut b = note.split_whitespace();
            let prefix = a
                .by_ref()
                .zip(&mut b)
                .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
                .count();
            if prefix > 0
                && !note
                    .to_ascii_lowercase()
                    .starts_with(&text.to_ascii_lowercase())
            {
                // A single-word label (e.g. "Phase 1") offers too little
                // evidence for removing a baseline number from a header.
                let total = label.split_whitespace().count();
                // The note must name the metric, or name the stock/flow
                // whose header appends a spelled-out calendar date.
                let dated = label.split_whitespace().nth(1).is_some_and(|m| {
                    matches!(
                        m.to_ascii_lowercase().as_str(),
                        "january"
                            | "february"
                            | "march"
                            | "april"
                            | "may"
                            | "june"
                            | "july"
                            | "august"
                            | "september"
                            | "october"
                            | "november"
                            | "december"
                    )
                }) && label
                    .split_whitespace()
                    .last()
                    .and_then(|s| s.parse::<u8>().ok())
                    .is_some_and(|d| (1..=31).contains(&d));
                if total < 2 || (prefix < 2 && !dated) {
                    continue;
                }
                corroborated |= prefix == total;
                *label_counts.entry(label.to_lowercase()).or_insert(0_usize) += 1;
                notes.labels.insert(text.clone(), (label.into(), n));
            }
        }
        notes
            .labels
            .retain(|_, (label, _)| label_counts[&label.to_lowercase()] == 1);
        if !corroborated
            || notes
                .labels
                .values()
                .map(|(_, n)| n)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                < 2
        {
            notes.labels.clear();
        }
        notes
    }
}

fn split_unit(name: &str) -> (&str, Option<String>) {
    if let Some(prefix) = name.strip_suffix(')')
        && let Some((label, inside)) = prefix.rsplit_once('(')
        && let Some(unit) = spoken_unit(inside.trim())
    {
        return (label.trim_end(), Some(unit));
    }
    (name, None)
}

fn spoken_unit(text: &str) -> Option<String> {
    let mut parts = text.split_whitespace();
    let first = parts.next()?;
    let scale = match first.to_ascii_lowercase().as_str() {
        "1000" | "1,000" | "thousand" | "thousands" => "thousand",
        "1000000" | "1,000,000" | "million" | "millions" => "million",
        "1000000000" | "1,000,000,000" | "billion" | "billions" => "billion",
        _ => "",
    };
    let measure = if scale.is_empty() {
        text
    } else {
        text[first.len()..].trim()
    };
    let word = measure.to_ascii_lowercase();
    let unit = match word.as_str() {
        "" if !scale.is_empty() => "",
        "%" => "percent",
        "$" => "dollars",
        "lb" | "lbs" => "pounds",
        "kg" => "kilograms",
        "km" => "kilometers",
        "mm" => "millimeters",
        "cm" => "centimeters",
        "ms" => "milliseconds",
        "°c" => "degrees Celsius",
        "°f" => "degrees Fahrenheit",
        "usd" | "eur" | "gbp" | "cad" | "aud" | "jpy" => measure,
        "pound" | "pounds" | "dollar" | "dollars" | "euro" | "euros" | "cents" | "percent"
        | "percentage points" | "basis points" | "grams" | "kilograms" | "tons" | "tonnes"
        | "ounces" | "liters" | "litres" | "gallons" | "barrels" | "meters" | "metres" | "feet"
        | "miles" | "acres" | "hectares" | "minutes" | "seconds" | "hours" | "days" | "years"
        | "people" | "units" | "shares" => &word,
        _ => return None,
    };
    Some(
        [scale, unit]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

pub(super) fn read_value(headers: &[Header], columns: Range<usize>, value: &str, out: &mut String) {
    let mut labels = Vec::new();
    let mut units = Vec::new();
    for h in headers
        .iter()
        .filter(|h| h.columns.start < columns.end && columns.start < h.columns.end)
    {
        // A named lower band, e.g. Production / Pounds, also states a
        // unit. An ordinary column named "Pounds" remains its own heading.
        if h.unit.is_none()
            && !labels.is_empty()
            && let Some(unit) = spoken_unit(&h.name)
        {
            units.push(unit);
        } else {
            if !h.name.is_empty() {
                labels.push(h.name.as_str());
            }
            if let Some(unit) = &h.unit {
                units.push(unit.clone());
            }
        }
    }
    if labels.is_empty() {
        out.push_str(&format!("Column {}", columns.start + 1));
    } else {
        out.push_str(&labels.join(", "));
    }
    out.push_str(", ");
    if value.is_empty() {
        out.push_str("blank");
    } else {
        out.push_str(value);
        if !units.is_empty() {
            let units = units.join(", ");
            if value.chars().any(|c| c.is_ascii_digit())
                && value
                    .chars()
                    .all(|c| c.is_ascii_digit() || " ,.-+−–()/".contains(c))
            {
                out.push(' ');
                out.push_str(&units);
            } else {
                out.push_str(&format!(" (reported units: {units})"));
            }
        }
    }
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
}
