use super::package::{Reading, Xml};

const NAMED: &[(char, &str)] = &[
    ('α', "alpha"),
    ('β', "beta"),
    ('γ', "gamma"),
    ('δ', "delta"),
    ('ϵ', "epsilon"),
    ('ε', "varepsilon"),
    ('ζ', "zeta"),
    ('η', "eta"),
    ('θ', "theta"),
    ('ϑ', "vartheta"),
    ('ι', "iota"),
    ('κ', "kappa"),
    ('λ', "lambda"),
    ('μ', "mu"),
    ('ν', "nu"),
    ('ξ', "xi"),
    ('π', "pi"),
    ('ρ', "rho"),
    ('σ', "sigma"),
    ('ς', "varsigma"),
    ('τ', "tau"),
    ('υ', "upsilon"),
    ('φ', "varphi"),
    ('ϕ', "phi"),
    ('χ', "chi"),
    ('ψ', "psi"),
    ('ω', "omega"),
    ('Γ', "Gamma"),
    ('Δ', "Delta"),
    ('Θ', "Theta"),
    ('Λ', "Lambda"),
    ('Ξ', "Xi"),
    ('Π', "Pi"),
    ('Σ', "Sigma"),
    ('Υ', "Upsilon"),
    ('Φ', "Phi"),
    ('Ψ', "Psi"),
    ('Ω', "Omega"),
    ('∞', "infty"),
    ('∂', "partial"),
    ('∇', "nabla"),
    ('±', "pm"),
    ('∓', "mp"),
    ('×', "times"),
    ('÷', "div"),
    ('⋅', "cdot"),
    ('·', "cdot"),
    ('∗', "ast"),
    ('∘', "circ"),
    ('≤', "leq"),
    ('≥', "geq"),
    ('≠', "neq"),
    ('≈', "approx"),
    ('≡', "equiv"),
    ('∼', "sim"),
    ('≃', "simeq"),
    ('≅', "cong"),
    ('∝', "propto"),
    ('≪', "ll"),
    ('≫', "gg"),
    ('∈', "in"),
    ('∉', "notin"),
    ('∋', "ni"),
    ('⊂', "subset"),
    ('⊆', "subseteq"),
    ('⊃', "supset"),
    ('⊇', "supseteq"),
    ('∪', "cup"),
    ('∩', "cap"),
    ('∅', "emptyset"),
    ('∀', "forall"),
    ('∃', "exists"),
    ('¬', "neg"),
    ('∧', "wedge"),
    ('∨', "vee"),
    ('⊕', "oplus"),
    ('⊗', "otimes"),
    ('→', "rightarrow"),
    ('←', "leftarrow"),
    ('↔', "leftrightarrow"),
    ('⇒', "Rightarrow"),
    ('⇐', "Leftarrow"),
    ('⇔', "Leftrightarrow"),
    ('↦', "mapsto"),
    ('…', "ldots"),
    ('⋯', "cdots"),
    ('⋮', "vdots"),
    ('⋱', "ddots"),
    ('∑', "sum"),
    ('∏', "prod"),
    ('∐', "coprod"),
    ('∫', "int"),
    ('∬', "iint"),
    ('∭', "iiint"),
    ('∮', "oint"),
    ('⋃', "bigcup"),
    ('⋂', "bigcap"),
    ('⋁', "bigvee"),
    ('⋀', "bigwedge"),
    ('√', "surd"),
    ('ℏ', "hbar"),
    ('ℓ', "ell"),
    ('ℜ', "Re"),
    ('ℑ', "Im"),
    ('ℵ', "aleph"),
    ('∠', "angle"),
    ('⊥', "perp"),
    ('∥', "parallel"),
    ('⟨', "langle"),
    ('⟩', "rangle"),
    ('⌊', "lfloor"),
    ('⌋', "rfloor"),
    ('⌈', "lceil"),
    ('⌉', "rceil"),
    ('‖', "|"),
    ('′', "prime"),
    ('°', "degree"),
];

const FUNCTIONS: &[&str] = &[
    "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "coth", "csc", "deg", "det", "dim",
    "exp", "gcd", "hom", "inf", "ker", "lg", "lim", "liminf", "limsup", "ln", "log", "max", "min",
    "sec", "sin", "sinh", "sup", "tan", "tanh",
];

fn signs(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if let Some((_, name)) = NAMED.iter().find(|(sign, _)| *sign == c) {
            out.push('\\');
            out.push_str(name);
            if name.ends_with(|c: char| c.is_ascii_alphabetic()) {
                out.push(' ');
            }
            continue;
        }
        match c {
            '\u{1d400}'..='\u{1d7ff}' => out.push(lettered(c)),
            '\\' => out.push_str("\\backslash "),
            '{' | '}' | '#' | '%' | '&' | '$' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '−' | '–' => out.push('-'),
            '\u{2061}'..='\u{2064}' => {}
            c => out.push(c),
        }
    }
    out
}

fn lettered(c: char) -> char {
    let code = c as u32 - 0x1d400;
    if code < 0x2a4 {
        let at = (code % 52) as u8;
        return char::from(if at < 26 { b'A' + at } else { b'a' + at - 26 });
    }
    if code >= 0x3ce {
        return char::from(b'0' + ((code - 0x3ce) % 10) as u8);
    }
    c
}

fn group(node: Xml<'_>, name: &str) -> String {
    node.part(name).map(within).unwrap_or_default()
}

fn property<'a>(node: Xml<'a>, group: &str, name: &str) -> Option<&'a str> {
    node.part(group)?
        .part(name)
        .map(|n| n.value("val").unwrap_or_default())
}

fn within(node: Xml<'_>) -> String {
    let mut out = String::new();
    for child in node.parts() {
        out.push_str(&latex(child));
    }
    out.trim().to_owned()
}

fn base(text: String) -> String {
    let single = text.chars().count() == 1
        || (text.starts_with('\\') && text[1..].chars().all(|c| c.is_ascii_alphabetic()));
    if single { text } else { format!("{{{text}}}") }
}

fn fence(sign: &str) -> String {
    match sign {
        "" => ".".to_owned(),
        "{" => "\\{".to_owned(),
        "}" => "\\}".to_owned(),
        other => signs(other).trim().to_owned(),
    }
}

pub fn latex(node: Xml<'_>) -> String {
    match node.tag_name().name() {
        "r" => {
            let text: String = node
                .parts()
                .filter(|n| n.is("t"))
                .filter_map(|n| n.text())
                .collect();
            let set = |name: &str| node.parts().any(|n| n.is("rPr") && n.part(name).is_some());
            let upright = node
                .parts()
                .filter(|n| n.is("rPr"))
                .find_map(|n| n.part("sty"))
                .and_then(|n| n.value("val"))
                == Some("p");
            let word = text.trim();
            if FUNCTIONS.contains(&word) {
                format!("\\{word} ")
            } else if set("nor")
                || (upright && word.chars().filter(|c| c.is_alphabetic()).count() > 1)
            {
                format!("\\text{{{text}}}")
            } else {
                signs(&text)
            }
        }
        "f" => {
            let (top, under) = (group(node, "num"), group(node, "den"));
            match property(node, "fPr", "type") {
                Some("noBar") => format!("\\genfrac{{}}{{}}{{0pt}}{{}}{{{top}}}{{{under}}}"),
                Some("lin" | "skw") => format!("{}/{}", base(top), base(under)),
                _ => format!("\\frac{{{top}}}{{{under}}}"),
            }
        }
        "sSup" => format!("{}^{{{}}}", base(group(node, "e")), group(node, "sup")),
        "sSub" => format!("{}_{{{}}}", base(group(node, "e")), group(node, "sub")),
        "sSubSup" => format!(
            "{}_{{{}}}^{{{}}}",
            base(group(node, "e")),
            group(node, "sub"),
            group(node, "sup")
        ),
        "sPre" => format!(
            "{{}}_{{{}}}^{{{}}}{}",
            group(node, "sub"),
            group(node, "sup"),
            base(group(node, "e"))
        ),
        "rad" => match group(node, "deg") {
            degree if degree.is_empty() => format!("\\sqrt{{{}}}", group(node, "e")),
            degree => format!("\\sqrt[{degree}]{{{}}}", group(node, "e")),
        },
        "nary" => {
            let sign = property(node, "naryPr", "chr").unwrap_or("∫");
            let mut out = signs(sign).trim().to_owned();
            for (mark, name) in [('_', "sub"), ('^', "sup")] {
                let limit = group(node, name);
                if !limit.is_empty() {
                    out.push_str(&format!("{mark}{{{limit}}}"));
                }
            }
            format!("{out} {}", group(node, "e"))
        }
        "d" => {
            let sign = |name: &str, usual: &'static str| {
                property(node, "dPr", name).map_or_else(|| usual.to_owned(), str::to_owned)
            };
            let (open, close) = (sign("begChr", "("), sign("endChr", ")"));
            let between = format!(" {} ", fence(&sign("sepChr", "|")));
            let parts: Vec<String> = node.parts().filter(|n| n.is("e")).map(within).collect();
            let inside = parts.join(&between);
            let tall = [
                "\\frac",
                "\\genfrac",
                "\\begin",
                "\\sum",
                "\\int",
                "\\prod",
                "\\under",
                "\\over",
            ]
            .iter()
            .any(|mark| inside.contains(mark));
            if tall || open.is_empty() || close.is_empty() {
                format!(
                    "\\left{}{inside}\\right{}",
                    spaced(&fence(&open)),
                    spaced(&fence(&close))
                )
            } else {
                format!(
                    "{}{inside}{}",
                    spaced(&fence(&open)),
                    spaced(&fence(&close))
                )
            }
        }
        "m" => {
            let rows: Vec<String> = node
                .parts()
                .filter(|n| n.is("mr"))
                .map(|row| {
                    let cells: Vec<String> =
                        row.parts().filter(|n| n.is("e")).map(within).collect();
                    cells.join(" & ")
                })
                .collect();
            format!("\\begin{{matrix}} {} \\end{{matrix}}", rows.join(" \\\\ "))
        }
        "eqArr" => {
            let rows: Vec<String> = node.parts().filter(|n| n.is("e")).map(within).collect();
            format!(
                "\\begin{{aligned}} {} \\end{{aligned}}",
                rows.join(" \\\\ ")
            )
        }
        "func" => {
            let name = group(node, "fName");
            format!("{} {}", name.trim(), group(node, "e"))
        }
        "limLow" => {
            let main = group(node, "e");
            if main.starts_with('\\') && main[1..].chars().all(|c| c.is_ascii_alphabetic()) {
                format!("{main}_{{{}}}", group(node, "lim"))
            } else {
                format!("\\underset{{{}}}{{{main}}}", group(node, "lim"))
            }
        }
        "limUpp" => format!(
            "\\overset{{{}}}{{{}}}",
            group(node, "lim"),
            group(node, "e")
        ),
        "acc" => {
            let over = match property(node, "accPr", "chr") {
                Some("\u{303}") => "tilde",
                Some("\u{304}" | "\u{305}" | "¯") => "bar",
                Some("\u{307}") => "dot",
                Some("\u{308}") => "ddot",
                Some("\u{20d7}" | "→") => "vec",
                Some("\u{30c}") => "check",
                Some("\u{306}") => "breve",
                _ => "hat",
            };
            format!("\\{over}{{{}}}", group(node, "e"))
        }
        "bar" => match property(node, "barPr", "pos") {
            Some("top") => format!("\\overline{{{}}}", group(node, "e")),
            _ => format!("\\underline{{{}}}", group(node, "e")),
        },
        "groupChr" => {
            let above = property(node, "groupChrPr", "pos") == Some("top");
            let side = if above { "overbrace" } else { "underbrace" };
            format!("\\{side}{{{}}}", group(node, "e"))
        }
        "borderBox" => format!("\\boxed{{{}}}", group(node, "e")),
        "rPr" | "ctrlPr" | "oMathParaPr" | "argPr" => String::new(),
        "t" => signs(node.text().unwrap_or_default()),
        "del" | "moveFrom" => String::new(),
        _ => within(node),
    }
}

fn spaced(sign: &str) -> String {
    if sign.ends_with(|c: char| c.is_ascii_alphabetic()) {
        format!("{sign} ")
    } else {
        sign.to_owned()
    }
}

fn argued(text: &str) -> Option<(Vec<&str>, &str)> {
    let inner = text.trim_start().strip_prefix('(')?;
    let (mut depth, mut from) = (0, 0);
    let mut parts = Vec::new();
    let mut escaped = false;
    for (at, c) in inner.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' if depth == 0 => {
                parts.push(&inner[from..at]);
                return Some((parts, &inner[at + 1..]));
            }
            ')' => depth -= 1,
            ',' | ';' if depth == 0 => {
                parts.push(&inner[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    None
}

fn drawn(text: &str, nesting: u32) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(kind) = rest.chars().next() else {
            break;
        };
        if !kind.is_ascii_alphabetic() {
            out.push(kind);
            rest = &rest[kind.len_utf8()..];
            continue;
        }
        let open = rest.find('(').unwrap_or(rest.len());
        let (settings, tail) = rest.split_at(open);
        let Some((parts, tail)) = argued(tail).filter(|_| nesting < 20) else {
            out.push_str(rest);
            return out;
        };
        rest = tail;
        let inner: Vec<String> = parts.iter().map(|part| drawn(part, nesting + 1)).collect();
        let held = inner.join(", ");
        match kind.to_ascii_lowercase() {
            'f' => match inner.as_slice() {
                [over, under] => out.push_str(&format!("\\frac{{{over}}}{{{under}}}")),
                _ => out.push_str(&held),
            },
            'r' => match inner.as_slice() {
                [root, under] if !root.trim().is_empty() => {
                    out.push_str(&format!("\\sqrt[{root}]{{{under}}}"));
                }
                _ => out.push_str(&format!(
                    "\\sqrt{{{}}}",
                    inner.last().map_or("", String::as_str)
                )),
            },
            's' if settings.contains("\\do") => out.push_str(&format!("_{{{held}}}")),
            's' => out.push_str(&format!("^{{{held}}}")),
            'i' => match inner.as_slice() {
                [low, high, body] => {
                    let sign = if settings.contains("\\su") {
                        "\\sum"
                    } else if settings.contains("\\pr") {
                        "\\prod"
                    } else {
                        "\\int"
                    };
                    out.push_str(&format!("{sign}_{{{low}}}^{{{high}}} {body}"));
                }
                _ => out.push_str(&held),
            },
            'b' => out.push_str(&format!("({held})")),
            'a' => out.push_str(&inner.join(" \\\\ ")),
            _ => out.push_str(&held),
        }
    }
    out.push_str(rest);
    out
}

fn reading(code: &str) -> Option<String> {
    let over = code.trim_start().strip_prefix("\\o")?;
    let (parts, rest) = argued(&over[over.find('(')?..])?;
    let [raised, base] = parts.as_slice() else {
        return None;
    };
    let raised = raised.trim_start().strip_prefix("\\s")?;
    let (small, _) = argued(&raised[raised.find('(')?..])?;
    let plain = |text: &str| !text.contains('\\') && !text.trim().is_empty();
    (rest.trim().is_empty() && plain(base) && small.iter().all(|part| plain(part)))
        .then(|| format!("{}({})", base.trim(), small.join("").trim()))
}

pub fn equation(code: &str) -> Option<String> {
    let code = code.trim_start();
    let head = code.get(..2)?;
    if !head.eq_ignore_ascii_case("eq") {
        return None;
    }
    let mut code = &code[2..];
    if !code.starts_with([' ', '\\']) {
        return None;
    }
    while let Some(rest) = code.trim_start().strip_prefix("\\*") {
        let rest = rest.trim_start();
        let end = match rest.strip_prefix('"') {
            Some(quoted) => quoted.find('"').map_or(rest.len(), |end| end + 2),
            None => rest.find([' ', '\\']).unwrap_or(rest.len()),
        };
        code = &rest[end..];
    }
    if let Some(text) = reading(code) {
        return Some(text);
    }
    let text = drawn(code, 0);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then(|| {
        if text.contains(['\\', '^', '_']) {
            format!("${text}$")
        } else {
            text
        }
    })
}
