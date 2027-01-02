//! Numbers as charts print them: with currency signs, percent signs, scale
//! suffixes, grouped digits, decimal commas and bracketed negatives.
use serde::{Deserialize, Serialize};

/// How a number is written, so that a measured value can be written alike.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Style {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub suffix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<char>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub comma: bool,
}

impl Style {
    /// Only compare units that are actually printed. Digits on their own
    /// make no unit claim, and a short label may omit part of a unit.
    pub fn allows(&self, other: &Self) -> bool {
        if [self, other]
            .iter()
            .any(|s| !s.prefix.is_empty() && s.suffix.contains(['%', '‰']))
        {
            return false;
        }
        let plain = |s: &Self| s.prefix.is_empty() && s.suffix.is_empty();
        if plain(self) || plain(other) {
            return true;
        }
        let prefix = !self.prefix.is_empty() && !other.prefix.is_empty();
        let suffix = !self.suffix.is_empty() && !other.suffix.is_empty();
        (prefix || suffix)
            && (!prefix || self.prefix == other.prefix)
            && (!suffix || self.suffix == other.suffix)
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq)]
pub struct Num {
    pub value: f64,
    pub decimals: u8,
    pub style: Style,
    /// "<1", "~5": not the value itself.
    pub loose: bool,
    /// Written as a power of ten.
    pub power: bool,
}

impl Num {
    /// Half of the last printed digit.
    pub fn slack(&self) -> f64 {
        0.5 * 10f64.powi(-i32::from(self.decimals))
    }
}

const MINUS: [char; 5] = ['-', '\u{2212}', '\u{2013}', '\u{2014}', '\u{2010}'];

pub(crate) fn qualifier(c: char) -> bool {
    matches!(c, '<' | '>' | '≤' | '≥' | '≦' | '≧' | '~' | '≈' | '≃' | '±')
}

/// Every plausible reading of the text as one number. The most usual reading
/// comes first. "1.234" can be a fraction or a thousand with a point.
pub fn readings(text: &str) -> Vec<Num> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 24 {
        return Vec::new();
    }
    if let Some(num) = power(text) {
        return vec![num];
    }
    let mut rest: Vec<char> = text
        .chars()
        .map(|c| {
            if matches!(c, '\u{a0}' | '\u{202f}' | '\u{2009}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut negative = false;
    let mut loose = false;
    let mut prefix = String::new();
    if rest.len() > 2 && rest[0] == '(' && rest[rest.len() - 1] == ')' {
        negative = true;
        rest = rest[1..rest.len() - 1].to_vec();
    }
    let digit = rest.iter().position(char::is_ascii_digit);
    let Some(mut first) = digit else {
        return Vec::new();
    };
    if first > 0 && matches!(rest[first - 1], '.' | ',') {
        first -= 1;
    }
    let head: String = rest[..first].iter().collect();
    let mut signs = 0;
    let mut last = ' ';
    for c in head.chars() {
        // Some programs print a sign twice when they change the font for it.
        if std::mem::replace(&mut last, c) == c && MINUS.contains(&c) {
            continue;
        }
        if MINUS.contains(&c) {
            negative = true;
            signs += 1;
        } else if c == '+' {
            signs += 1;
        } else if qualifier(c) {
            loose = true;
        } else if c == '(' {
            // "$(4)"
        } else {
            prefix.push(c);
        }
    }
    let prefix = prefix.trim().to_owned();
    if signs > 1 || !currency(&prefix) {
        return Vec::new();
    }
    let last = rest.iter().rposition(char::is_ascii_digit).unwrap_or(first);
    let body: String = rest[first..=last].iter().collect();
    let tail: String = rest[last + 1..].iter().collect();
    let mut suffix = tail.trim().to_owned();
    if suffix.starts_with(')') && head.contains('(') {
        negative = true;
        suffix = suffix[1..].trim().to_owned();
    }
    if !unit(&suffix) {
        return Vec::new();
    }
    let mut out: Vec<Num> = Vec::new();
    for (value, decimals, group, comma) in digits(&body) {
        let value = if negative { -value } else { value };
        out.push(Num {
            value,
            decimals,
            style: Style {
                prefix: prefix.clone(),
                suffix: suffix.clone(),
                group,
                comma,
            },
            loose,
            power: false,
        });
    }
    out
}

/// "10³", also with a factor before it.
fn power(text: &str) -> Option<Num> {
    const RAISED: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let at = text.find(|c| c == '⁻' || RAISED.contains(&c))?;
    let (head, tail) = text.split_at(at);
    let digits = tail.strip_prefix('⁻').unwrap_or(tail);
    let mut exponent = 0i32;
    for c in digits.chars() {
        exponent = exponent * 10 + RAISED.iter().position(|r| *r == c)? as i32;
        // Stop before another digit could overflow, even on a long
        // superscript that happens to start with zeroes.
        if exponent > 30 {
            return None;
        }
    }
    if digits.is_empty() {
        return None;
    }
    let exponent = if digits.len() < tail.len() {
        -exponent
    } else {
        exponent
    };
    let factor = head.strip_suffix("10")?.trim();
    let factor = if factor.is_empty() {
        1.0
    } else {
        factor.strip_suffix(['×', 'x', '·'])?.trim().parse().ok()?
    };
    Some(Num {
        value: factor * 10f64.powi(exponent),
        decimals: (-exponent).clamp(0, 12) as u8,
        style: Style::default(),
        loose: false,
        power: true,
    })
}

/// The usual reading.
pub fn read(text: &str) -> Option<Num> {
    readings(text).into_iter().next()
}

fn currency(prefix: &str) -> bool {
    prefix.is_empty()
        || (prefix.chars().count() <= 4
            && prefix
                .chars()
                .all(|c| "$€£¥₹₩₽¢".contains(c) || c.is_ascii_uppercase())
            && (prefix.chars().any(|c| "$€£¥₹₩₽¢".contains(c))
                || matches!(
                    prefix,
                    "USD" | "EUR" | "GBP" | "CHF" | "INR" | "RMB" | "CNY" | "Rs"
                )))
}

/// Suffixes that belong to a number and are not words of a sentence.
fn unit(suffix: &str) -> bool {
    let s = suffix.trim_end_matches(['*', '†', '.']);
    s.is_empty()
        || s.chars().all(|c| "%‰°€£$¥x×".contains(c))
        || matches!(
            s,
            "k" | "K"
                | "m"
                | "M"
                | "bn"
                | "Bn"
                | "BN"
                | "b"
                | "B"
                | "tn"
                | "T"
                | "trn"
                | "mn"
                | "mln"
                | "Mn"
                | "G"
                | "GW"
                | "MW"
                | "TWh"
                | "Mt"
                | "Gt"
                | "p"
                | "pp"
                | "pps"
                | "ppt"
                | "pts"
                | "bp"
                | "bps"
                | "X"
                | "€m"
                | "€bn"
                | "%pts"
                | "°C"
                | "°F"
                | "Cr"
                | "million"
                | "billion"
                | "trillion"
                | "k€"
                | "M€"
        )
}

fn digits(body: &str) -> Vec<(f64, u8, Option<char>, bool)> {
    let clean = |s: &str| -> Option<f64> { s.parse::<f64>().ok() };
    let count = |c: char| body.chars().filter(|x| *x == c).count();
    if body
        .chars()
        .any(|c| !c.is_ascii_digit() && !matches!(c, '.' | ',' | ' ' | '\'' | '\u{2019}'))
    {
        return Vec::new();
    }
    let grouped = |sep: char| -> bool {
        let whole = body
            .split(if sep == '.' { ',' } else { '.' })
            .next()
            .unwrap_or("");
        let parts: Vec<&str> = whole.split(sep).collect();
        parts.len() > 1
            && (1..=3).contains(&parts[0].len())
            && parts[0] != "0"
            && parts[1..].iter().all(|p| p.len() == 3)
            || (parts.len() > 2
                // 1,44,237: the Indian grouping
                && parts[parts.len() - 1].len() == 3
                && parts[1..parts.len() - 1].iter().all(|p| p.len() == 2 || p.len() == 3)
                && (1..=2).contains(&parts[0].len()))
    };
    let mut out = Vec::new();
    let mut push = |text: String, group: Option<char>, comma: bool| {
        if let Some(value) = clean(&text) {
            let decimals = text.split_once('.').map_or(0, |(_, f)| f.len().min(9)) as u8;
            out.push((value, decimals, group, comma));
        }
    };
    if body.contains(' ') || body.contains('\'') || body.contains('\u{2019}') {
        let sep = if body.contains(' ') {
            ' '
        } else if body.contains('\'') {
            '\''
        } else {
            '\u{2019}'
        };
        if !grouped(sep) || count('.') + count(',') > 1 {
            return Vec::new();
        }
        push(
            body.replace(sep, "").replace(',', "."),
            Some(sep),
            body.contains(','),
        );
        return out;
    }
    match (count('.'), count(',')) {
        (0, 0) => push(body.to_owned(), None, false),
        (1, 0) => {
            push(body.to_owned(), None, false);
            if grouped('.') {
                push(body.replace('.', ""), Some('.'), true);
            }
        }
        (0, 1) => {
            if grouped(',') {
                push(body.replace(',', ""), Some(','), false);
            }
            push(body.replace(',', "."), None, true);
        }
        (0, _) if grouped(',') => push(body.replace(',', ""), Some(','), false),
        (_, 0) if grouped('.') => push(body.replace('.', ""), Some('.'), true),
        (1, _) if grouped(',') && body.rfind('.') > body.rfind(',') => {
            push(body.replace(',', ""), Some(','), false);
        }
        (_, 1) if grouped('.') && body.rfind(',') > body.rfind('.') => {
            push(body.replace('.', "").replace(',', "."), Some('.'), true);
        }
        _ => {}
    }
    out
}

/// Writes a value with a fixed number of decimals in a given style.
/// The number with the fewest digits that lies within `slack` of a value, and
/// its decimal places.
pub fn plainest(value: f64, slack: f64) -> (f64, u8) {
    for place in (-6..=9).rev() {
        for half in [1.0, 0.5] {
            let unit = 10f64.powi(place) * half;
            let near = (value / unit).round() * unit;
            if (near - value).abs() <= slack && (near != 0.0 || value.abs() <= slack) {
                let digits = if half < 1.0 && place <= 0 {
                    1 - place
                } else {
                    -place
                };
                return (near, digits.clamp(0, 9) as u8);
            }
        }
    }
    (value, 6)
}

pub fn write(value: f64, decimals: u8, style: &Style) -> String {
    let mut text = format!("{:.*}", usize::from(decimals), value.abs());
    let zero = text.chars().all(|c| matches!(c, '0' | '.'));
    let (whole, fraction) = match text.split_once('.') {
        Some((w, f)) => (w.to_owned(), Some(f.to_owned())),
        None => (std::mem::take(&mut text), None),
    };
    let whole = match style.group {
        Some(sep) if whole.len() > 3 => {
            let mut out = String::new();
            for (i, c) in whole.chars().enumerate() {
                if i > 0 && (whole.len() - i) % 3 == 0 {
                    out.push(sep);
                }
                out.push(c);
            }
            out
        }
        _ => whole,
    };
    let sign = if value < 0.0 && !zero { "-" } else { "" };
    let point = if style.comma { ',' } else { '.' };
    let fraction = fraction.map_or(String::new(), |f| format!("{point}{f}"));
    let space = if style.suffix.chars().next().is_some_and(char::is_alphabetic)
        && style.suffix.chars().count() > 2
    {
        " "
    } else {
        ""
    };
    format!(
        "{sign}{}{whole}{fraction}{space}{}",
        style.prefix, style.suffix
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_the_way_charts_print_them() {
        let first = |t: &str| read(t).map(|n| n.value);
        assert_eq!(first("$1,600"), Some(1600.0));
        assert_eq!(first("14 000"), Some(14000.0));
        assert_eq!(first("−4.5%"), Some(-4.5));
        assert_eq!(first("(0.4703)"), Some(-0.4703));
        assert_eq!(first("$(4)"), Some(-4.0));
        assert_eq!(first("5,15"), Some(5.15));
        assert_eq!(first("1,44,237"), Some(144_237.0));
        assert_eq!(first("$214B"), Some(214.0));
        assert_eq!(first("Q3-2019"), None);
        assert_eq!(first("2015/2016"), None);
        assert_eq!(first("0–100k"), None);
        assert_eq!(readings("1.234").len(), 2);
        let style = read("$1,600").unwrap().style;
        assert_eq!(write(-1234.56, 1, &style), "-$1,234.6");
    }
}
