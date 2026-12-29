//! Read a small, unambiguous subset of TeX. Unknown syntax always keeps the
//! whole original formula; a partial pronunciation can change its meaning.

pub(super) fn speak(source: &str) -> String {
    let mut input = source.trim();
    sequence(&mut input, 0).unwrap_or_else(|| format!("Formula in source notation, {source}"))
}

fn sequence(input: &mut &str, depth: usize) -> Option<String> {
    if depth > 32 {
        return None;
    }
    let mut tokens = Vec::new();
    loop {
        *input = input.trim_start();
        if input.is_empty() {
            return (depth == 0).then(|| tokens.join(" "));
        }
        if input.starts_with('}') {
            *input = &input[1..];
            return (depth > 0).then(|| tokens.join(" "));
        }
        tokens.push(token(input, depth)?);
    }
}

fn argument(input: &mut &str, depth: usize) -> Option<String> {
    *input = input.trim_start();
    if let Some(rest) = input.strip_prefix('{') {
        *input = rest;
        sequence(input, depth + 1)
    } else {
        // In TeX an unbraced argument is a single token, even in x^23.
        let ch = input.chars().next()?;
        if ch.is_alphanumeric() {
            *input = &input[ch.len_utf8()..];
            Some(ch.to_string())
        } else {
            None
        }
    }
}

fn token(input: &mut &str, depth: usize) -> Option<String> {
    let ch = input.chars().next()?;
    *input = &input[ch.len_utf8()..];
    let spoken = match ch {
        '=' => "equals",
        '+' => "plus",
        '-' | '−' => "minus",
        '*' | '×' | '·' => "times",
        '/' | '÷' => "divided by",
        '≤' => "less than or equal to",
        '≥' => "greater than or equal to",
        '<' if input.starts_with('=') => {
            *input = &input[1..];
            "less than or equal to"
        }
        '>' if input.starts_with('=') => {
            *input = &input[1..];
            "greater than or equal to"
        }
        '!' if input.starts_with('=') => {
            *input = &input[1..];
            "not equal to"
        }
        '<' => "less than",
        '>' => "greater than",
        '≠' => "not equal to",
        '≈' => "approximately equals",
        '±' => "plus or minus",
        '²' => "squared",
        '³' => "cubed",
        '(' => "open parenthesis",
        ')' => "close parenthesis",
        ',' => ",",
        'π' => "pi",
        '∞' => "infinity",
        '^' | '_' => {
            let arg = argument(input, depth)?;
            return Some(match (ch, arg.as_str()) {
                ('^', "2") => "squared".into(),
                ('^', "3") => "cubed".into(),
                ('^', _) => format!("to the power of {arg}"),
                _ => format!("subscript {arg}"),
            });
        }
        '\\' => {
            if let Some(rest) = input.strip_prefix('%') {
                *input = rest;
                return Some("percent".into());
            }
            let end = input
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(input.len());
            let (command, rest) = input.split_at(end);
            *input = rest;
            match command {
                "times" | "cdot" => "times",
                "div" => "divided by",
                "le" | "leq" => "less than or equal to",
                "ge" | "geq" => "greater than or equal to",
                "ne" | "neq" => "not equal to",
                "approx" => "approximately equals",
                "pm" => "plus or minus",
                "infty" => "infinity",
                "frac" | "dfrac" | "tfrac" => {
                    return Some(format!(
                        "fraction {} over {}, end fraction",
                        argument(input, depth)?,
                        argument(input, depth)?
                    ));
                }
                "sqrt" => {
                    return Some(format!(
                        "square root of {}, end root",
                        argument(input, depth)?
                    ));
                }
                "tag" => {
                    return Some(format!("equation {}", argument(input, depth)?));
                }
                "alpha" | "beta" | "gamma" | "delta" | "theta" | "lambda" | "mu" | "pi"
                | "sigma" | "omega" => command,
                _ => return None,
            }
        }
        c if c.is_alphanumeric() || c == '.' => {
            let end = input
                .find(|v: char| !(v.is_alphanumeric() || v == '.') || matches!(v, '²' | '³' | 'π'))
                .unwrap_or(input.len());
            let (rest, tail) = input.split_at(end);
            *input = tail;
            return Some(format!("{c}{rest}"));
        }
        _ => return None,
    };
    Some(spoken.into())
}
