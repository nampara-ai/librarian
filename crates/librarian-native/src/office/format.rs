#[derive(Clone, Debug, PartialEq)]
enum Token {
    Text(String),
    Digit(char),
    Point,
    Percent,
    Power(bool),
    Slash,
    General,
    Content,
    Year(usize),
    Month(usize),
    Minute(usize),
    Day(usize),
    Hour(usize),
    Second(usize),
    Fraction(usize),
    Half(bool),
    Elapsed(char, usize),
}

#[derive(Clone, Debug, Default)]
struct Section {
    tokens: Vec<Token>,
    rule: Option<(String, f64)>,
    grouped: bool,
    scale: i32,
    dated: bool,
    halved: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Format {
    sections: Vec<Section>,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

pub fn builtin(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "General",
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 | 6 => "\"$\"#,##0_);(\"$\"#,##0)",
        7 | 8 => "\"$\"#,##0.00_);(\"$\"#,##0.00)",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 | 27..=36 | 50..=58 => "m/d/yyyy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yyyy h:mm",
        37 | 38 => "#,##0_);(#,##0)",
        39 | 40 => "#,##0.00_);(#,##0.00)",
        41 => "#,##0_);(#,##0);\"-\";@",
        42 => "\"$\"#,##0_);(\"$\"#,##0);\"$-\";@",
        43 => "#,##0.00_);(#,##0.00);\"-\";@",
        44 => "\"$\"#,##0.00_);(\"$\"#,##0.00);\"$-\";@",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

fn section(signs: &[char]) -> Section {
    let mut found = Section::default();
    let tokens = &mut found.tokens;
    let mut at = 0;
    let text = |tokens: &mut Vec<Token>, c: char| match tokens.last_mut() {
        Some(Token::Text(text)) => text.push(c),
        _ => tokens.push(Token::Text(c.to_string())),
    };
    while at < signs.len() {
        let c = signs[at];
        let run = signs[at..]
            .iter()
            .take_while(|other| other.eq_ignore_ascii_case(&c))
            .count();
        let rest: String = signs[at..].iter().take(7).collect();
        let lower = rest.to_ascii_lowercase();
        match c {
            '"' => {
                at += 1;
                while at < signs.len() && signs[at] != '"' {
                    text(tokens, signs[at]);
                    at += 1;
                }
                at += 1;
            }
            '\\' | '!' => {
                if let Some(next) = signs.get(at + 1) {
                    text(tokens, *next);
                }
                at += 2;
            }
            '_' => {
                text(tokens, ' ');
                at += 2;
            }
            '*' => at += 2,
            '[' => {
                let end = signs[at..]
                    .iter()
                    .position(|c| *c == ']')
                    .map_or(signs.len(), |end| at + end);
                let inside: String = signs[at + 1..end].iter().collect();
                let first = inside.chars().next().unwrap_or(' ').to_ascii_lowercase();
                if let Some(rest) = inside.strip_prefix('$') {
                    for c in rest.split('-').next().unwrap_or_default().chars() {
                        text(tokens, c);
                    }
                } else if matches!(first, 'h' | 'm' | 's')
                    && inside.chars().all(|c| c.eq_ignore_ascii_case(&first))
                {
                    tokens.push(Token::Elapsed(first, inside.len()));
                } else if matches!(first, '<' | '>' | '=') {
                    let cut = inside
                        .find(|c: char| !matches!(c, '<' | '>' | '='))
                        .unwrap_or(inside.len());
                    if let Ok(limit) = inside[cut..].trim().parse() {
                        found.rule = Some((inside[..cut].to_owned(), limit));
                    }
                }
                at = end + 1;
            }
            _ if lower.starts_with("general") => {
                tokens.push(Token::General);
                at += 7;
            }
            _ if lower.starts_with("am/pm") => {
                tokens.push(Token::Half(true));
                found.halved = true;
                at += 5;
            }
            _ if lower.starts_with("a/p") => {
                tokens.push(Token::Half(false));
                found.halved = true;
                at += 3;
            }
            '0' if matches!(tokens.last(), Some(Token::Point))
                && matches!(
                    tokens.len().checked_sub(2).map(|i| &tokens[i]),
                    Some(Token::Second(_) | Token::Elapsed('s', _))
                ) =>
            {
                tokens.pop();
                tokens.push(Token::Fraction(run));
                at += run;
            }
            '0' | '#' | '?' => {
                tokens.push(Token::Digit(c));
                at += 1;
            }
            '.' => {
                tokens.push(Token::Point);
                at += 1;
            }
            ',' => {
                let before = matches!(tokens.last(), Some(Token::Digit(_)));
                let after = signs[at + run..]
                    .iter()
                    .find(|c| !matches!(c, ','))
                    .is_some_and(|c| matches!(c, '0' | '#' | '?'));
                if before && after {
                    found.grouped = true;
                } else if before {
                    found.scale -= 3 * run as i32;
                } else {
                    text(tokens, ',');
                }
                at += run;
            }
            '%' => {
                tokens.push(Token::Percent);
                found.scale += 2;
                at += 1;
            }
            'E' | 'e' if matches!(signs.get(at + 1), Some('+' | '-')) => {
                tokens.push(Token::Power(signs[at + 1] == '+'));
                at += 2;
            }
            '/' if matches!(tokens.last(), Some(Token::Digit(_)))
                && matches!(signs.get(at + 1), Some('?' | '#' | '0'..='9')) =>
            {
                tokens.push(Token::Slash);
                at += 1;
            }
            '@' => {
                tokens.push(Token::Content);
                at += 1;
            }
            'y' | 'Y' | 'e' => {
                tokens.push(Token::Year(run));
                at += run;
            }
            'm' | 'M' => {
                tokens.push(Token::Month(run));
                at += run;
            }
            'd' | 'D' => {
                tokens.push(Token::Day(run));
                at += run;
            }
            'h' | 'H' => {
                tokens.push(Token::Hour(run));
                at += run;
            }
            's' | 'S' => {
                tokens.push(Token::Second(run));
                at += run;
            }
            c => {
                text(tokens, c);
                at += 1;
            }
        }
    }
    let clock: Vec<usize> = (0..tokens.len())
        .filter(|at| {
            matches!(
                tokens[*at],
                Token::Year(_)
                    | Token::Month(_)
                    | Token::Day(_)
                    | Token::Hour(_)
                    | Token::Second(_)
                    | Token::Elapsed(..)
            )
        })
        .collect();
    found.dated = !clock.is_empty();
    for (rank, at) in clock.iter().enumerate() {
        if let Token::Month(count) = tokens[*at]
            && count <= 2
        {
            let hour = rank.checked_sub(1).is_some_and(|before| {
                matches!(
                    tokens[clock[before]],
                    Token::Hour(_) | Token::Elapsed('h', _)
                )
            });
            let second = clock
                .get(rank + 1)
                .is_some_and(|next| matches!(tokens[*next], Token::Second(_)));
            if hour || second {
                tokens[*at] = Token::Minute(count);
            }
        }
    }
    found
}

fn digits(value: f64) -> (Vec<u8>, i32) {
    let text = format!("{value:.14e}");
    let (mantissa, power) = text.split_once('e').unwrap_or((&text, "0"));
    (
        mantissa
            .bytes()
            .filter(u8::is_ascii_digit)
            .map(|b| b - b'0')
            .collect(),
        power.parse().unwrap_or(0),
    )
}

fn fixed(value: f64, places: usize) -> (String, String) {
    let (mut signs, power) = digits(value.abs());
    let keep = power + 1 + places as i32;
    if keep < 0 {
        return ("0".to_owned(), "0".repeat(places));
    }
    let keep = keep as usize;
    let mut power = power;
    if keep < signs.len() {
        let up = signs[keep] >= 5;
        signs.truncate(keep);
        if up {
            let mut at = keep;
            loop {
                if at == 0 {
                    signs.insert(0, 1);
                    power += 1;
                    break;
                }
                at -= 1;
                if signs[at] == 9 {
                    signs[at] = 0;
                } else {
                    signs[at] += 1;
                    break;
                }
            }
        }
    }
    let at = |place: i32| -> char {
        let index = power - place;
        if index < 0 {
            return '0';
        }
        signs
            .get(index as usize)
            .map_or('0', |digit| char::from(b'0' + digit))
    };
    let whole: String = (0..=power.max(0)).rev().map(at).collect();
    let part: String = (1..=places as i32).map(|place| at(-place)).collect();
    (whole, part)
}

pub fn general(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let (signs, power) = digits(value);
    let sign = if value < 0.0 { "-" } else { "" };
    let last = signs.iter().rposition(|digit| *digit != 0).unwrap_or(0) as i32;
    if !(-9..=20).contains(&power) {
        let rest: String = signs[1..=last.max(0) as usize]
            .iter()
            .map(|digit| char::from(b'0' + digit))
            .collect();
        let point = if rest.is_empty() { "" } else { "." };
        return format!("{sign}{}{point}{rest}E{power:+03}", signs[0]);
    }
    let (whole, part) = fixed(value, (last - power).max(0) as usize);
    if part.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{part}")
    }
}

struct Moment {
    year: i64,
    month: usize,
    day: i64,
    weekday: usize,
    seconds: f64,
}

fn moment(serial: f64, later: bool, places: usize) -> Moment {
    let unit = 10f64.powi(places as i32);
    let total = (serial * 86_400.0 * unit).round() / unit;
    let days = (total / 86_400.0).floor();
    let seconds = total - days * 86_400.0;
    let days = days as i64;
    if !later && days == 60 {
        return Moment {
            year: 1900,
            month: 2,
            day: 29,
            weekday: 3,
            seconds,
        };
    }
    let since = if later {
        days - 24_107
    } else if days < 60 {
        days - 25_568
    } else {
        days - 25_569
    };
    let shifted = since + 719_468;
    let era = shifted.div_euclid(146_097);
    let within = shifted.rem_euclid(146_097);
    let years = (within - within / 1460 + within / 36_524 - within / 146_096) / 365;
    let ordinal = within - (365 * years + years / 4 - years / 100);
    let slot = (5 * ordinal + 2) / 153;
    let month = if slot < 10 { slot + 3 } else { slot - 9 };
    Moment {
        year: years + era * 400 + i64::from(month <= 2),
        month: month as usize,
        day: ordinal - (153 * slot + 2) / 5 + 1,
        weekday: (since + 4).rem_euclid(7) as usize,
        seconds,
    }
}

impl Section {
    fn calendar(&self, value: f64, later: bool) -> String {
        let places = self
            .tokens
            .iter()
            .map(|token| match token {
                Token::Fraction(count) => *count,
                _ => 0,
            })
            .max()
            .unwrap_or(0);
        let when = moment(value, later, places);
        let whole = when.seconds.floor() as i64;
        let (hour, minute, second) = (whole / 3600, whole / 60 % 60, whole % 60);
        let padded = |number: i64, count: usize| {
            if count >= 2 {
                format!("{number:02}")
            } else {
                number.to_string()
            }
        };
        let mut out = String::new();
        for token in &self.tokens {
            match token {
                Token::Text(text) => out.push_str(text),
                Token::Year(count) if *count <= 2 => {
                    out.push_str(&format!("{:02}", when.year.rem_euclid(100)));
                }
                Token::Year(_) => out.push_str(&format!("{:04}", when.year)),
                Token::Month(count) => match count {
                    1 | 2 => out.push_str(&padded(when.month as i64, *count)),
                    3 => out.push_str(&MONTHS[when.month - 1][..3]),
                    5 => out.push_str(&MONTHS[when.month - 1][..1]),
                    _ => out.push_str(MONTHS[when.month - 1]),
                },
                Token::Day(count) => match count {
                    1 | 2 => out.push_str(&padded(when.day, *count)),
                    3 => out.push_str(&DAYS[when.weekday][..3]),
                    _ => out.push_str(DAYS[when.weekday]),
                },
                Token::Hour(count) => {
                    let shown = if self.halved {
                        (hour + 11) % 12 + 1
                    } else {
                        hour
                    };
                    out.push_str(&padded(shown, *count));
                }
                Token::Minute(count) => out.push_str(&padded(minute, *count)),
                Token::Second(count) => out.push_str(&padded(second, *count)),
                Token::Fraction(count) => {
                    let unit = 10f64.powi(*count as i32);
                    let part = ((when.seconds - when.seconds.floor()) * unit).round() as i64;
                    out.push_str(&format!(".{part:0count$}"));
                }
                Token::Half(long) => out.push_str(match (long, hour < 12) {
                    (true, true) => "AM",
                    (true, false) => "PM",
                    (false, true) => "A",
                    (false, false) => "P",
                }),
                Token::Elapsed(unit, count) => {
                    let all = (value * 86_400.0).round() as i64;
                    let shown = match unit {
                        'h' => all / 3600,
                        'm' => all / 60,
                        _ => all,
                    };
                    out.push_str(&padded(shown, *count));
                }
                Token::Point => out.push('.'),
                Token::Slash => out.push('/'),
                Token::Digit(sign) => out.push(*sign),
                Token::Percent => out.push('%'),
                Token::General | Token::Content => out.push_str(&general(value)),
                Token::Power(_) => {}
            }
        }
        out
    }

    fn number(&self, value: f64) -> String {
        if self.tokens.contains(&Token::Slash) {
            return self.ratio(value);
        }
        let scaled = value.abs() * 10f64.powi(self.scale);
        let point = self
            .tokens
            .iter()
            .position(|token| matches!(token, Token::Point))
            .unwrap_or(self.tokens.len());
        let power = self
            .tokens
            .iter()
            .position(|token| matches!(token, Token::Power(_)));
        let end = power.unwrap_or(self.tokens.len());
        let slots = |from: usize, to: usize| {
            self.tokens
                .get(from.min(to)..to)
                .unwrap_or_default()
                .iter()
                .filter(|token| matches!(token, Token::Digit(_)))
                .count()
        };
        let places = slots(point, end);
        let before = slots(0, point.min(end));
        let mut exponent = 0;
        let mut shown = scaled;
        if power.is_some() && scaled > 0.0 {
            exponent = scaled.log10().floor() as i32;
            let step = before.max(1) as i32;
            exponent = exponent.div_euclid(step) * step;
            shown = scaled / 10f64.powi(exponent);
        }
        let (whole, part) = fixed(shown, places);
        let whole = whole.trim_start_matches('0');
        let least = self.tokens[..point.min(end)]
            .iter()
            .skip_while(|token| !matches!(token, Token::Digit('0')))
            .filter(|token| matches!(token, Token::Digit(_)))
            .count();
        let whole = format!("{whole:0>least$}");
        let count = whole.len();
        let mut out = String::new();
        let mut signs = whole.chars().enumerate();
        let mut put = |out: &mut String, wanted: usize| {
            for _ in 0..wanted {
                if let Some((at, sign)) = signs.next() {
                    if self.grouped && at > 0 && (count - at) % 3 == 0 {
                        out.push(',');
                    }
                    out.push(sign);
                }
            }
        };
        let mut left = before;
        let mut decimals = part.chars();
        let mut held = String::new();
        let mut pointed = false;
        for (at, token) in self.tokens.iter().enumerate() {
            match token {
                Token::Digit(_) if at < point && at < end => {
                    let wanted = if left == before {
                        count.saturating_sub(before - 1)
                    } else {
                        usize::from(count >= left)
                    };
                    put(&mut out, wanted);
                    left -= 1;
                }
                Token::Digit(kind) if at < end => {
                    let sign = decimals.next().unwrap_or('0');
                    if sign == '0' && *kind != '0' {
                        held.push('0');
                        continue;
                    }
                    if !pointed {
                        out.push('.');
                        pointed = true;
                    }
                    out.push_str(&held);
                    held.clear();
                    out.push(sign);
                }
                Token::Digit(_) | Token::Point => {}
                Token::Power(plus) => {
                    let width = slots(at, self.tokens.len()).max(1);
                    let sign = match (exponent < 0, plus) {
                        (true, _) => "-",
                        (false, true) => "+",
                        _ => "",
                    };
                    out.push_str(&format!("E{sign}{:0width$}", exponent.abs()));
                }
                Token::Percent => out.push('%'),
                Token::Text(text) => out.push_str(text),
                Token::General | Token::Content => out.push_str(&general(value.abs())),
                _ => {}
            }
        }
        out
    }

    fn ratio(&self, value: f64) -> String {
        let size = value.abs();
        let slash = self
            .tokens
            .iter()
            .position(|token| *token == Token::Slash)
            .unwrap_or(0);
        let width = self.tokens[slash..]
            .iter()
            .filter(|token| matches!(token, Token::Digit(_)))
            .count()
            .clamp(1, 3);
        let whole = size.floor();
        let rest = size - whole;
        let limit = 10u32.pow(width as u32) - 1;
        let best = (1..=limit)
            .map(|under| ((rest * f64::from(under)).round(), f64::from(under)))
            .min_by(|a, b| {
                (rest - a.0 / a.1)
                    .abs()
                    .total_cmp(&(rest - b.0 / b.1).abs())
            })
            .unwrap_or((0.0, 1.0));
        if best.0 == 0.0 {
            return general(whole);
        }
        if best.0 == best.1 {
            return general(whole + 1.0);
        }
        if whole == 0.0 {
            format!("{}/{}", best.0, best.1)
        } else {
            format!("{whole} {}/{}", best.0, best.1)
        }
    }
}

impl Format {
    pub fn new(code: &str) -> Self {
        let signs: Vec<char> = code.chars().collect();
        let mut sections = Vec::new();
        let mut from = 0;
        let mut at = 0;
        while at < signs.len() {
            match signs[at] {
                '"' => {
                    at += 1;
                    while at < signs.len() && signs[at] != '"' {
                        at += 1;
                    }
                }
                '\\' | '_' | '*' => at += 1,
                ';' => {
                    sections.push(section(&signs[from..at]));
                    from = at + 1;
                }
                _ => {}
            }
            at += 1;
        }
        sections.push(section(&signs[from.min(signs.len())..]));
        Self { sections }
    }

    pub fn number(&self, value: f64, later: bool) -> String {
        let count = self.sections.len();
        let ruled = self.sections.iter().any(|section| section.rule.is_some());
        let at = if ruled {
            self.sections
                .iter()
                .position(|section| {
                    section
                        .rule
                        .as_ref()
                        .is_none_or(|(sign, limit)| match sign.as_str() {
                            "<" => value < *limit,
                            "<=" => value <= *limit,
                            ">" => value > *limit,
                            ">=" => value >= *limit,
                            "=" => value == *limit,
                            _ => value != *limit,
                        })
                })
                .unwrap_or(0)
        } else {
            match count {
                0 | 1 => 0,
                _ if value < 0.0 => 1,
                2 => 0,
                _ if value == 0.0 => 2,
                _ => 0,
            }
        };
        let Some(section) = self.sections.get(at) else {
            return general(value);
        };
        if section.dated {
            if value < 0.0 {
                return general(value);
            }
            return section.calendar(value, later).trim().to_owned();
        }
        if section.tokens == [Token::General] || section.tokens.is_empty() && count == 1 {
            return general(value);
        }
        let shown = section.number(value).trim().to_owned();
        let signed =
            value < 0.0 && (at == 0 || ruled) && shown.contains(|c: char| ('1'..='9').contains(&c));
        if signed { format!("-{shown}") } else { shown }
    }

    pub fn text(&self, value: &str) -> Option<String> {
        let section = self.sections.get(3).or_else(|| {
            self.sections
                .first()
                .filter(|section| section.tokens.contains(&Token::Content))
        })?;
        if section.tokens == [Token::Content] || !section.tokens.contains(&Token::Content) {
            return None;
        }
        Some(
            section
                .tokens
                .iter()
                .map(|token| match token {
                    Token::Text(text) => text.as_str(),
                    Token::Content => value,
                    _ => "",
                })
                .collect::<String>()
                .trim()
                .to_owned(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Format;

    #[test]
    fn values_are_written_as_the_sheet_shows_them() {
        for (code, value, shown) in [
            ("General", 1234.5, "1234.5"),
            ("General", 0.1 + 0.2, "0.3"),
            ("0.00", 1.005, "1.01"),
            ("#,##0.00", 1234567.891, "1,234,567.89"),
            ("#,##0_);(#,##0)", -1234.0, "(1,234)"),
            ("\"$\"#,##0.00", -5.5, "-$5.50"),
            ("0.0%", 0.1234, "12.3%"),
            ("0.00E+00", 12345.0, "1.23E+04"),
            ("000-00-0000", 123456789.0, "123-45-6789"),
            ("(###) ###-####", 2125551234.0, "(212) 555-1234"),
            ("#,##0,", 1234567.0, "1,235"),
            ("# ?/?", 2.5, "2 1/2"),
            ("m/d/yyyy", 45000.0, "3/15/2023"),
            ("yyyy-mm-dd hh:mm", 45000.75, "2023-03-15 18:00"),
            ("d-mmm-yy", 1.0, "1-Jan-00"),
            ("h:mm AM/PM", 0.5, "12:00 PM"),
            ("[h]:mm", 1.5, "36:00"),
            ("[$-409]mmmm d, yyyy;@", 45000.0, "March 15, 2023"),
            ("0.##", 1.5, "1.5"),
            ("[>=100]0;0.0", 5.0, "5.0"),
        ] {
            assert_eq!(Format::new(code).number(value, false), shown, "{code}");
        }
    }
}
