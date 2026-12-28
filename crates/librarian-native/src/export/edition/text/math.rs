//! Read a small, unambiguous subset of TeX. Unknown syntax always keeps the
//! whole original formula; a partial pronunciation can change its meaning.

pub(super) fn speak(source: &str) -> String {
    let mut input = source.trim();
    sequence(&mut input, 0, false)
        .unwrap_or_else(|| format!("Formula in source notation, {source}"))
}

fn sequence(input: &mut &str, depth: usize, in_script: bool) -> Option<String> {
    if depth > 32 {
        return None;
    }
    let mut tokens = Vec::new();
    loop {
        *input = input.trim_start();
        if input.is_empty() {
            return (depth == 0).then(|| join_spoken(&tokens));
        }
        if input.starts_with('}') {
            *input = &input[1..];
            return (depth > 0).then(|| join_spoken(&tokens));
        }
        tokens.push(token(input, depth, in_script)?);
    }
}

fn join_spoken(tokens: &[String]) -> String {
    let mut out = String::new();
    for tok in tokens {
        if tok.is_empty() {
            continue;
        }
        if !out.is_empty() {
            if tok == "," {
                if !out.ends_with(',') {
                    out.push(',');
                }
                continue;
            }
            out.push(' ');
        }
        out.push_str(tok);
    }
    out
}

fn argument(input: &mut &str, depth: usize, in_script: bool) -> Option<String> {
    *input = input.trim_start();
    if let Some(rest) = input.strip_prefix('{') {
        *input = rest;
        sequence(input, depth + 1, in_script)
    } else if input.starts_with('\\') {
        token(input, depth + 1, in_script)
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

/// True when the spoken script text is a single simple word/number (no spaces,
/// signs, punctuation, or nested script phrases).
fn is_simple_atom(spoken: &str) -> bool {
    !spoken.is_empty()
        && !spoken.contains([' ', ','])
        && spoken.chars().all(|c| c.is_alphanumeric() || c == '.')
}

/// True when the remaining tokens at the current brace level start with a hard
/// boundary that unambiguously terminates a simple single-atom script.
fn at_script_boundary(rest: &str, is_sup: bool) -> bool {
    let r = rest.trim_start();
    if r.is_empty()
        || r.starts_with(['}', ')', ']'])
        || r.starts_with("\\tag")
        || r.starts_with("\\right")
    {
        return true;
    }
    if is_sup {
        r.starts_with(['=', '<', '>', '≤', '≥', '≠', '≈'])
            || r.starts_with("\\le")
            || r.starts_with("\\ge")
            || r.starts_with("\\ne")
            || r.starts_with("\\approx")
    } else {
        // Moving directly from a simple subscript to a superscript (`x_i^2`) leaves the subscript.
        r.starts_with('^')
    }
}

fn speak_fence(rest: &mut &str, open: bool) -> Option<&'static str> {
    *rest = rest.trim_start();
    if let Some(tail) = rest.strip_prefix("\\{") {
        *rest = tail;
        return Some(if open { "open brace" } else { "close brace" });
    }
    if let Some(tail) = rest.strip_prefix("\\}") {
        *rest = tail;
        return Some(if open { "open brace" } else { "close brace" });
    }
    if let Some(tail) = rest.strip_prefix("\\|") {
        *rest = tail;
        return Some(if open { "open norm" } else { "close norm" });
    }
    let ch = rest.chars().next()?;
    *rest = &rest[ch.len_utf8()..];
    match ch {
        '(' => Some("open parenthesis"),
        ')' => Some("close parenthesis"),
        '[' => Some("open bracket"),
        ']' => Some("close bracket"),
        '|' => Some("vertical bar"),
        '.' => Some(""),
        _ => None,
    }
}

fn speak_big_op(name: &str, input: &mut &str, depth: usize) -> Option<String> {
    let mut lower = None;
    let mut upper = None;
    for _ in 0..2 {
        let trimmed = input.trim_start();
        if let Some(rest) = trimmed.strip_prefix('_') {
            if lower.is_some() {
                break;
            }
            *input = rest;
            lower = Some(argument(input, depth, false)?);
        } else if let Some(rest) = trimmed.strip_prefix('^') {
            if upper.is_some() {
                break;
            }
            *input = rest;
            upper = Some(argument(input, depth, false)?);
        } else {
            break;
        }
    }
    Some(match (lower, upper) {
        (Some(l), Some(u)) => format!("{name} from {l} to {u}, end limits,"),
        (Some(l), None) => format!("{name} over {l}, end limit,"),
        (None, Some(u)) => format!("{name} to {u}, end limit,"),
        (None, None) => name.to_owned(),
    })
}

fn token(input: &mut &str, depth: usize, in_script: bool) -> Option<String> {
    let ch = input.chars().next()?;
    *input = &input[ch.len_utf8()..];
    let spoken = match ch {
        '=' => "equals",
        '+' => "plus",
        '-' | '−' => "minus",
        '*' | '×' | '·' => "times",
        '/' | '÷' => "divided by",
        '≤' | '⩽' => "less than or equal to",
        '≥' | '⩾' => "greater than or equal to",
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
        '[' => "open bracket",
        ']' => "close bracket",
        '|' => "vertical bar",
        ',' => ",",
        'π' => "pi",
        '∞' => "infinity",
        '^' | '_' => {
            let is_sup = ch == '^';
            let arg = argument(input, depth, true)?;
            if is_sup && arg == "2" {
                return Some("squared".into());
            }
            if is_sup && arg == "3" {
                return Some("cubed".into());
            }
            let close = in_script || !is_simple_atom(&arg) || !at_script_boundary(input, is_sup);
            let trail = !input.trim_start().is_empty() && !input.trim_start().starts_with('}');
            return Some(match (is_sup, close, trail) {
                (true, true, true) => format!("to the power of {arg}, end power,"),
                (true, true, false) => format!("to the power of {arg}, end power"),
                (true, false, _) => format!("to the power of {arg}"),
                (false, true, true) => format!("subscript {arg}, end subscript,"),
                (false, true, false) => format!("subscript {arg}, end subscript"),
                (false, false, _) => format!("subscript {arg}"),
            });
        }
        '\\' => {
            if let Some(rest) = input.strip_prefix('%') {
                *input = rest;
                return Some("percent".into());
            }
            if let Some(rest) = input.strip_prefix('{') {
                *input = rest;
                return Some("open brace".into());
            }
            if let Some(rest) = input.strip_prefix('}') {
                *input = rest;
                return Some("close brace".into());
            }
            if let Some(rest) = input.strip_prefix([',', ';', ':', '!', ' ']) {
                *input = rest;
                return Some(String::new());
            }
            let end = input
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(input.len());
            let (command, rest) = input.split_at(end);
            *input = rest;
            match command {
                "times" | "cdot" => "times",
                "div" => "divided by",
                "le" | "leq" | "leqslant" => "less than or equal to",
                "ge" | "geq" | "geqslant" => "greater than or equal to",
                "ne" | "neq" => "not equal to",
                "approx" => "approximately equals",
                "pm" => "plus or minus",
                "infty" => "infinity",
                "sim" => "distributed as",
                "in" => "in",
                "cap" => "intersection",
                "cup" => "union",
                "rightarrow" | "to" => "approaches",
                "partial" => "partial",
                "left" => speak_fence(input, true)?,
                "right" => speak_fence(input, false)?,
                "sum" => return speak_big_op("sum", input, depth),
                "prod" => return speak_big_op("product", input, depth),
                "int" => return speak_big_op("integral", input, depth),
                "lim" => return speak_big_op("limit", input, depth),
                "mathrm" | "text" | "operatorname" => return argument(input, depth, in_script),
                "underbrace" | "overbrace" => {
                    let body = argument(input, depth, false)?;
                    let is_under = command == "underbrace";
                    let expected = if is_under { '_' } else { '^' };
                    let note = if let Some(rest) = input.trim_start().strip_prefix(expected) {
                        *input = rest;
                        Some(argument(input, depth, false)?)
                    } else {
                        None
                    };
                    let label = if is_under { "underbrace" } else { "overbrace" };
                    return Some(match note {
                        Some(n) => format!("{body}, {label} {n}, end {label}"),
                        None => format!("{body}, {label}, end {label}"),
                    });
                }
                "frac" | "dfrac" | "tfrac" => {
                    return Some(format!(
                        "fraction {} over {}, end fraction",
                        argument(input, depth, false)?,
                        argument(input, depth, false)?
                    ));
                }
                "sqrt" => {
                    let trimmed = input.trim_start();
                    if let Some(after_open) = trimmed.strip_prefix('[') {
                        let close = after_open.find(']')?;
                        let mut idx_src = &after_open[..close];
                        let index = sequence(&mut idx_src, 0, false)?;
                        *input = &after_open[close + 1..];
                        let body = argument(input, depth, false)?;
                        return Some(if index == "3" {
                            format!("cube root of {body}, end root")
                        } else {
                            format!("root with index {index}, of {body}, end root")
                        });
                    }
                    return Some(format!(
                        "square root of {}, end root",
                        argument(input, depth, false)?
                    ));
                }
                "tag" => {
                    return Some(format!("equation {}", argument(input, depth, false)?));
                }
                "alpha" | "beta" | "gamma" | "delta" | "epsilon" | "varepsilon" | "zeta"
                | "eta" | "theta" | "kappa" | "lambda" | "mu" | "nu" | "xi" | "pi" | "rho"
                | "sigma" | "tau" | "phi" | "varphi" | "chi" | "psi" | "omega" | "Delta"
                | "Gamma" | "Lambda" | "Omega" | "Phi" | "Pi" | "Psi" | "Sigma" | "Theta" => {
                    command
                }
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

#[cfg(test)]
mod tests {
    use super::speak;

    #[test]
    fn telephone_exponent_pair_is_audibly_distinct() {
        let a = speak(r"\frac{x^{n+1}}{y} \tag{7}");
        let b = speak(r"\frac{x^{n}+1}{y} \tag{7}");
        assert_ne!(a, b);
        assert_eq!(
            a,
            "fraction x to the power of n plus 1, end power over y, end fraction equation 7"
        );
        assert_eq!(
            b,
            "fraction x to the power of n, end power, plus 1 over y, end fraction equation 7"
        );
    }

    #[test]
    fn nested_scripts_subscripts_short_powers_and_fallback() {
        // Short powers remain pleasant and unambiguous.
        assert_eq!(speak("x^{2} + 1"), "x squared plus 1");
        assert_eq!(speak("x^{3} + 1"), "x cubed plus 1");
        assert_eq!(
            speak(r"\frac{x^{n}}{y}"),
            "fraction x to the power of n over y, end fraction"
        );

        // Nested exponents stay distinct from power-of-a-power.
        let nested = speak("x^{2^{n}} + 1");
        let grouped = speak("(x^{2})^{n} + 1");
        assert_ne!(nested, grouped);
        assert_eq!(
            nested,
            "x to the power of 2 to the power of n, end power, end power, plus 1"
        );
        assert_eq!(
            grouped,
            "open parenthesis x squared close parenthesis to the power of n, end power, plus 1"
        );

        // Subscript scope stays distinct.
        assert_ne!(speak("y_{i+1}"), speak("y_{i} + 1"));
        assert_eq!(speak("y_{i+1}"), "y subscript i plus 1, end subscript");
        assert_eq!(speak("y_{i} + 1"), "y subscript i, end subscript, plus 1");

        // Indexed roots, tall fences, negative exponents, and limits speak cleanly.
        assert_eq!(
            speak(r"\sqrt[3]{\frac{x + 1}{y}}"),
            "cube root of fraction x plus 1 over y, end fraction, end root"
        );
        assert_eq!(
            speak(r"6.022 \times 10^{-3} + 1"),
            "6.022 times 10 to the power of minus 3, end power, plus 1"
        );
        assert_eq!(
            speak(r"\sum_{i=1}^{n} \frac{x_{i}}{n}"),
            "sum from i equals 1 to n, end limits, fraction x subscript i over n, end fraction"
        );

        // Unknown syntax still fails closed to literal source notation.
        assert!(
            speak(r"\begin{matrix} a & b \end{matrix}").starts_with("Formula in source notation,")
        );
    }
}
