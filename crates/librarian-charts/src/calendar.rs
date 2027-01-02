//! Categories that count: years, half-years, quarters, months and numbered
//! items. An axis often names every second or fifth one only; the others
//! follow from the regular progression.

use crate::months::{self, Language};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MonthForm {
    Digits(usize),
    Name {
        letters: usize,
        upper: bool,
        lower: bool,
        language: Language,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    Year(usize),
    /// The year after the one named before: "2015/16".
    Next(usize),
    Quarter,
    Half,
    Month(MonthForm),
    Count,
}

/// The way a date is written, with places for its numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    parts: Vec<Part>,
    /// Steps to a year: 1, 2, 4 or 12; 0 for plain counting.
    pub rate: u32,
}

/// Reads the name of a month. English comes first, the other languages in turn.
fn month(word: &str, language: Language) -> Option<(usize, MonthForm)> {
    let low = word.trim_end_matches('.').to_lowercase();
    let at = months::find(language, &low)?;
    let count = low.chars().count();
    let whole = months::name(language, at).chars().count();
    let form = MonthForm::Name {
        letters: if count == whole && count > 3 {
            99
        } else {
            count
        },
        upper: word.chars().nth(1).is_some_and(char::is_uppercase),
        lower: word.chars().next().is_some_and(char::is_lowercase),
        language,
    };
    Some((at, form))
}

fn pieces(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let class = |c: char| {
        if c.is_ascii_digit() {
            0
        } else if c.is_alphabetic() {
            1
        } else {
            2
        }
    };
    let mut last = None;
    for c in text.chars() {
        if last == Some(class(c))
            && let Some(part) = out.last_mut()
        {
            part.push(c);
        } else {
            out.push(c.to_string());
        }
        last = Some(class(c));
    }
    out
}

fn full(year: i64, digits: usize) -> i64 {
    if digits == 2 {
        if year >= 60 { 1900 + year } else { 2000 + year }
    } else {
        year
    }
}

/// Reads a date. Returns its form and its number in steps of the form.
pub fn read(text: &str) -> Option<(Form, i64)> {
    let worded = text.chars().filter(|c| c.is_alphabetic()).count() > 2;
    let languages = if worded { months::LANGUAGES } else { 1 };
    (0..languages).find_map(|language| read_in(text, language))
}

fn read_in(text: &str, language: Language) -> Option<(Form, i64)> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 24 {
        return None;
    }
    let raw = pieces(text);
    let mut parts: Vec<Part> = Vec::new();
    let (mut year, mut quarter, mut half, mut mon) = (None, None, None, None);
    let mut at = 0;
    while at < raw.len() {
        let piece = &raw[at];
        let next = raw.get(at + 1).map(String::as_str);
        let digits = piece.len();
        let number = piece.parse::<i64>().ok();
        let short = |s: &str| matches!(s, "Q" | "q" | "H" | "h");
        if let Some(n) = number {
            if digits == 1
                && next.is_some_and(short)
                && year.is_none()
                && quarter.is_none()
                && (1..=4).contains(&n)
            {
                // 3Q19
                let letter = next.unwrap_or_default().to_owned();
                if letter.eq_ignore_ascii_case("q") {
                    quarter = Some(n);
                    parts.push(Part::Quarter);
                } else {
                    half = Some(n);
                    parts.push(Part::Half);
                }
                parts.push(Part::Text(letter));
                at += 2;
                continue;
            }
            match year {
                None if digits == 4 && (1500..=2200).contains(&n) => {
                    year = Some(n);
                    parts.push(Part::Year(4));
                }
                None if digits == 2 && (mon.is_some() || quarter.is_some() || half.is_some()) => {
                    year = Some(full(n, 2));
                    parts.push(Part::Year(2));
                }
                None if digits == 2
                    && matches!(
                        raw.get(at.wrapping_sub(1)).map(String::as_str),
                        Some("'" | "\u{2019}" | "\u{2018}" | "FY" | "CY")
                    ) =>
                {
                    year = Some(full(n, 2));
                    parts.push(Part::Year(2));
                }
                Some(y) if digits == 2 && n == (y + 1) % 100 => parts.push(Part::Next(2)),
                Some(y) if digits == 4 && n == y + 1 => parts.push(Part::Next(4)),
                Some(_) if mon.is_none() && digits <= 2 && (1..=12).contains(&n) => {
                    mon = Some(n - 1);
                    parts.push(Part::Month(MonthForm::Digits(digits)));
                }
                // "01/15" and "1.2015" are months. Whether they are is seen from
                // the whole row.
                None if digits <= 2
                    && (1..=12).contains(&n)
                    && at == 0
                    && raw.len() == 3
                    && matches!(next, Some("/" | "." | "-"))
                    && matches!(raw[2].len(), 2 | 4) =>
                {
                    mon = Some(n - 1);
                    parts.push(Part::Month(MonthForm::Digits(digits)));
                }
                _ => return None,
            }
        } else if short(piece)
            && let Some(n) = next.and_then(|n| n.parse::<i64>().ok())
            && next.is_some_and(|n| n.len() == 1)
            && (1..=4).contains(&n)
        {
            parts.push(Part::Text(piece.clone()));
            if piece.eq_ignore_ascii_case("q") {
                quarter = Some(n);
                parts.push(Part::Quarter);
            } else {
                half = Some(n);
                parts.push(Part::Half);
            }
            at += 2;
            continue;
        } else if let Some((m, form)) = month(piece, language).filter(|_| mon.is_none()) {
            mon = Some(m as i64);
            parts.push(Part::Month(form));
        } else {
            // A trailing letter marks an estimate or a forecast.
            let word = piece.chars().all(char::is_alphabetic);
            if word
                && !matches!(piece.as_str(), "FY" | "CY")
                && !(year.is_some() && at + 1 >= raw.len() && piece.len() <= 3)
            {
                return None;
            }
            parts.push(Part::Text(piece.clone()));
        }
        at += 1;
    }
    let y = year?;
    let (rate, step) = match (quarter, half, mon) {
        (Some(q), None, None) => (4, q - 1),
        (None, Some(h), None) if h <= 2 => (2, h - 1),
        (None, None, Some(m)) => (12, m),
        (None, None, None) => (1, 0),
        _ => return None,
    };
    // "2024E" and "2024" are one form.
    while matches!(parts.last(), Some(Part::Text(t)) if t.chars().all(|c| c.is_alphabetic() || c == '*'))
        && parts.len() > 1
        && rate == 1
    {
        parts.pop();
    }
    Some((Form { parts, rate }, y * i64::from(rate) + step))
}

/// Reads an item of a numbered list or a plain whole number.
fn count(text: &str) -> Option<(Form, i64)> {
    let raw = pieces(text.trim());
    let mut value = None;
    let mut parts = Vec::new();
    for piece in raw {
        if let Ok(n) = piece.parse::<i64>() {
            if value.is_some() || piece.len() > 4 {
                return None;
            }
            value = Some(n);
            parts.push(Part::Count);
        } else {
            parts.push(Part::Text(piece));
        }
    }
    Some((Form { parts, rate: 0 }, value?))
}

/// Two-digit years that pass the turn of a century: "96", "98", "00", "02".
fn turn(labels: &[(f32, &str)]) -> Option<Vec<(f32, Form, i64)>> {
    let numbers: Vec<i64> = labels
        .iter()
        .map(|(_, t)| t.trim())
        .map(|t| (t.len() == 2).then(|| t.parse().ok()).flatten())
        .collect::<Option<_>>()?;
    let steps: Vec<i64> = numbers.windows(2).map(|w| w[1] - w[0]).collect();
    let back = steps.iter().position(|s| *s < 0)?;
    let usual = *steps.iter().find(|s| **s > 0)?;
    let even = steps.iter().enumerate().all(|(i, s)| {
        if i == back {
            s + 100 == usual
        } else {
            *s == usual
        }
    });
    (even && numbers.len() >= 4).then(|| {
        labels
            .iter()
            .zip(&numbers)
            .enumerate()
            .map(|(i, ((at, _), n))| {
                let form = Form {
                    parts: vec![Part::Year(2)],
                    rate: 1,
                };
                (*at, form, if i <= back { 1900 + n } else { 2000 + n })
            })
            .collect()
    })
}

impl Form {
    pub fn write(&self, step: i64) -> String {
        let rate = i64::from(self.rate.max(1));
        let (year, rest) = (step.div_euclid(rate), step.rem_euclid(rate));
        let mut out = String::new();
        for part in &self.parts {
            match part {
                Part::Text(t) => out.push_str(t),
                Part::Year(2) => out.push_str(&format!("{:02}", year.rem_euclid(100))),
                Part::Year(_) => out.push_str(&year.to_string()),
                Part::Next(2) => out.push_str(&format!("{:02}", (year + 1).rem_euclid(100))),
                Part::Next(_) => out.push_str(&(year + 1).to_string()),
                Part::Quarter | Part::Half => out.push_str(&(rest + 1).to_string()),
                Part::Month(MonthForm::Digits(n)) => {
                    out.push_str(&format!("{:0width$}", rest + 1, width = *n));
                }
                Part::Month(MonthForm::Name {
                    letters,
                    upper,
                    lower,
                    language,
                }) => {
                    let short = months::short(*language, rest as usize, *letters);
                    let mut chars = short.chars();
                    if *upper {
                        out.push_str(&short.to_uppercase());
                    } else if *lower {
                        out.push_str(&short);
                    } else if let Some(c) = chars.next() {
                        out.extend(c.to_uppercase());
                        out.push_str(chars.as_str());
                    }
                }
                Part::Count => out.push_str(&step.to_string()),
            }
        }
        out
    }

    /// The first letters of a month, in the language of the labels.
    fn short(&self, month: usize) -> String {
        let form = self.parts.iter().find_map(|p| match p {
            Part::Month(MonthForm::Name {
                language, lower, ..
            }) => Some((*language, *lower)),
            _ => None,
        });
        let (language, lower) = form.unwrap_or((0, false));
        let name = months::short(language, month, 3);
        let mut chars = name.chars();
        match chars.next() {
            Some(c) if !lower => c.to_uppercase().chain(chars).collect(),
            _ => name,
        }
    }

    /// The same form without the numbers, to tell whether two labels agree.
    fn like(&self, other: &Self) -> bool {
        self.rate == other.rate && self.parts.len() == other.parts.len()
    }
}

/// Dates along an axis: number of steps as a function of the position.
#[derive(Debug, Clone)]
pub struct Calendar {
    pub form: Form,
    base: f64,
    slope: f64,
}

impl Calendar {
    /// Fits the labels of an axis. Most of them must lie on one straight line.
    pub fn fit(labels: &[(f32, &str)]) -> Option<Self> {
        let read_all = |f: fn(&str) -> Option<(Form, i64)>| -> Vec<(f32, Form, i64)> {
            labels
                .iter()
                .filter_map(|(at, text)| f(text).map(|(form, n)| (*at, form, n)))
                .collect()
        };
        let mut dates = read_all(read);
        // One language for the whole row: the one that knows most labels.
        let known = (0..months::LANGUAGES)
            .map(|language| -> Vec<(f32, Form, i64)> {
                labels
                    .iter()
                    .filter_map(|(at, text)| read_in(text, language).map(|(f, n)| (*at, f, n)))
                    .collect()
            })
            .rev()
            .max_by_key(Vec::len);
        if let Some(known) = known.filter(|k| k.len() >= dates.len()) {
            dates = known;
        }
        // Two-digit years after a full one: "2015", "17", "19".
        if dates.len() * 2 < labels.len() {
            let mut century: Option<i64> = None;
            let mut mixed = Vec::new();
            for (at, text) in labels {
                let t = text
                    .trim()
                    .trim_start_matches(['\'', '\u{2019}', '\u{2018}']);
                if let Some((form, n)) = read(text).filter(|(f, _)| f.rate == 1) {
                    century = Some(n);
                    mixed.push((*at, form, n));
                } else if let (2, Ok(n), Some(last)) = (t.len(), t.parse::<i64>(), century) {
                    let mut y = last - last.rem_euclid(100) + n;
                    if y < last {
                        y += 100;
                    }
                    century = Some(y);
                    let year = Form {
                        parts: vec![Part::Year(4)],
                        rate: 1,
                    };
                    mixed.push((*at, year, y));
                }
            }
            if mixed.len() > dates.len() {
                dates = mixed;
            }
        }
        if dates.len() * 2 < labels.len()
            && let Some(years) = turn(labels)
        {
            dates = years;
        }
        if dates.len() * 2 < labels.len() || dates.len() < 2 {
            dates = read_all(count);
        }
        if dates.len() < 2 || dates.len() * 3 < labels.len() * 2 {
            return None;
        }
        let form = dates
            .iter()
            .max_by_key(|(_, f, _)| dates.iter().filter(|(_, g, _)| f.like(g)).count())?
            .1
            .clone();
        let points: Vec<(f64, f64)> = dates
            .iter()
            .filter(|(_, f, _)| f.like(&form))
            .map(|(at, _, n)| (f64::from(*at), *n as f64))
            .collect();
        let mut best: Option<(usize, f64, f64)> = None;
        for i in 0..points.len() {
            for j in i + 1..points.len() {
                let run = points[j].0 - points[i].0;
                if run.abs() < 1.0 || points[j].1 == points[i].1 {
                    continue;
                }
                let slope = (points[j].1 - points[i].1) / run;
                let base = points[i].1 - slope * points[i].0;
                let hits = points
                    .iter()
                    .filter(|(x, y)| (base + slope * x - y).abs() <= (2.0 * slope.abs()).min(0.3))
                    .count();
                if best.is_none_or(|(n, _, _)| hits > n) {
                    best = Some((hits, base, slope));
                }
            }
        }
        let (hits, base, slope) = best?;
        (hits >= 2 && hits * 4 >= points.len() * 3).then_some(Self { form, base, slope })
    }

    pub fn step(&self, at: f32) -> f64 {
        self.base + self.slope * f64::from(at)
    }

    pub fn at(&self, step: f64) -> f32 {
        ((step - self.base) / self.slope) as f32
    }

    pub fn slope(&self) -> f64 {
        self.slope
    }

    pub fn shift(&mut self, by: f64) {
        self.base += by;
    }

    /// The date at a position, written as the labels are when it falls on one
    /// of their steps, and with a quarter or month otherwise.
    pub fn name(&self, at: f32, spacing: f64) -> Option<String> {
        let step = self.step(at);
        let near = step.round();
        let rate = f64::from(self.form.rate);
        if self.form.rate == 0 || spacing > 0.9 {
            return ((step - near).abs() < 0.3).then(|| self.form.write(near as i64));
        }
        // Finer than the labels: name the part of the year.
        let years = step / rate;
        for (parts, fits) in [(1.0, 1.0), (2.0, 0.5), (4.0, 0.25), (12.0, 1.0 / 12.0)] {
            if spacing / rate < fits * 0.9 {
                continue;
            }
            let n = (years * parts).round();
            if (years * parts - n).abs() > 0.3 {
                return None;
            }
            let (year, rest) = (n.div_euclid(parts) as i64, n.rem_euclid(parts) as usize);
            return Some(match parts as u32 {
                1 => self.form.write(near as i64),
                2 => format!("H{} {year}", rest + 1),
                4 => format!("Q{} {year}", rest + 1),
                _ => format!("{} {year}", self.form.short(rest)),
            });
        }
        let n = (years * 12.0 + 1e-6).floor();
        let (year, rest) = (n.div_euclid(12.0) as i64, n.rem_euclid(12.0) as usize);
        let day = ((years * 12.0 - n) * 30.4).floor() as i64 + 1;
        Some(format!("{} {day}, {year}", self.form.short(rest)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_dates_follow_from_the_printed_ones() {
        let fill = |labels: &[(f32, &str)], at: f32| {
            Calendar::fit(labels).and_then(|c| c.name(at, c.slope().abs() * 10.0))
        };
        assert_eq!(
            fill(&[(0.0, "Q3-2019"), (30.0, "Q2-2020")], 20.0).as_deref(),
            Some("Q1-2020")
        );
        assert_eq!(
            fill(&[(0.0, "2018:12"), (30.0, "2019:03")], 10.0).as_deref(),
            Some("2019:01")
        );
        assert_eq!(
            fill(&[(0.0, "2015/2016"), (20.0, "2017/2018")], 10.0).as_deref(),
            Some("2016/2017")
        );
        assert_eq!(
            fill(&[(0.0, "2015"), (20.0, "17"), (40.0, "19")], 30.0).as_deref(),
            Some("2018")
        );
        assert_eq!(
            fill(
                &[(0.0, "96"), (20.0, "98"), (40.0, "00"), (60.0, "02")],
                30.0
            )
            .as_deref(),
            Some("99")
        );
        assert_eq!(
            fill(&[(0.0, "Nov-98"), (40.0, "Mar-99")], 20.0).as_deref(),
            Some("Jan-99")
        );
        assert_eq!(
            fill(&[(0.0, "janv-90"), (30.0, "oct-90")], 10.0).as_deref(),
            Some("avr-90")
        );
        assert_eq!(
            fill(&[(0.0, "янв.2020"), (30.0, "апр.2020")], 10.0).as_deref(),
            Some("фев.2020")
        );
        assert_eq!(
            fill(&[(0.0, "2010.1"), (30.0, "2010.4")], 10.0).as_deref(),
            Some("2010.2")
        );
        assert_eq!(fill(&[(0.0, "France"), (10.0, "Italy")], 5.0), None);
    }
}
