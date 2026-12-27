//! Categories that count: years, half-years, quarters, months and numbered
//! items. An axis often names every second or fifth one only; the others
//! follow from the regular progression.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MonthForm {
    Digits(usize),
    Name { letters: usize, upper: bool },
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

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

fn month(word: &str) -> Option<(usize, MonthForm)> {
    let low = word.trim_end_matches('.').to_lowercase();
    if low.len() < 3 {
        return None;
    }
    let at = MONTHS
        .iter()
        .position(|m| m.starts_with(&low) || low == "sept" && *m == "september")?;
    let form = MonthForm::Name {
        letters: if low.len() == MONTHS[at].len() && low.len() > 3 {
            99
        } else {
            low.len()
        },
        upper: word.chars().nth(1).is_some_and(char::is_uppercase),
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
                Some(_) if mon.is_none() && digits == 2 && (1..=12).contains(&n) => {
                    mon = Some(n - 1);
                    parts.push(Part::Month(MonthForm::Digits(2)));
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
        } else if let Some((m, form)) = month(piece).filter(|_| mon.is_none()) {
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
                Part::Month(MonthForm::Name { letters, upper }) => {
                    let name = MONTHS[rest as usize];
                    let short: String = name.chars().take(*letters).collect();
                    let mut chars = short.chars();
                    if *upper {
                        out.push_str(&short.to_uppercase());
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

    /// Moves the dates so that they agree with positions a constant distance
    /// away from the labels.
    pub fn slide(&mut self, by: f32) {
        self.base -= self.slope * f64::from(by);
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
                _ => {
                    let mut name = MONTHS[rest][..3].to_owned();
                    name[..1].make_ascii_uppercase();
                    format!("{name} {year}")
                }
            });
        }
        let n = (years * 12.0 + 1e-6).floor();
        let (year, rest) = (n.div_euclid(12.0) as i64, n.rem_euclid(12.0) as usize);
        let day = ((years * 12.0 - n) * 30.4).floor() as i64 + 1;
        let mut name = MONTHS[rest][..3].to_owned();
        name[..1].make_ascii_uppercase();
        Some(format!("{name} {day}, {year}"))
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
            fill(&[(0.0, "Nov-98"), (40.0, "Mar-99")], 20.0).as_deref(),
            Some("Jan-99")
        );
        assert_eq!(fill(&[(0.0, "France"), (10.0, "Italy")], 5.0), None);
    }
}
