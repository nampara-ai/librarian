use super::{
    math::{FUNCTIONS, fenced, signs},
    package::{Reading, Xml},
};

const NESTING: u32 = 60;

#[derive(Default)]
pub struct Markup {
    pub name: String,
    pub text: String,
    pub settings: Vec<(String, String)>,
    pub parts: Vec<Markup>,
}

impl Markup {
    pub fn read(node: Xml<'_>, depth: u32) -> Self {
        let parts = if depth > NESTING {
            Vec::new()
        } else {
            node.parts()
                .map(|child| Self::read(child, depth + 1))
                .collect()
        };
        Self {
            name: node.tag_name().name().to_owned(),
            text: node
                .children()
                .filter(|n| n.is_text())
                .filter_map(|n| n.text())
                .collect(),
            settings: node
                .attributes()
                .map(|a| (a.name().to_owned(), a.value().to_owned()))
                .collect(),
            parts,
        }
    }

    fn setting(&self, name: &str) -> Option<&str> {
        self.settings
            .iter()
            .find(|(own, _)| own == name)
            .map(|(_, value)| value.as_str())
    }

    fn at(&self, at: usize) -> String {
        self.parts.get(at).map(Self::latex).unwrap_or_default()
    }

    fn within(&self) -> String {
        joined(&self.parts)
    }

    fn base(&self) -> String {
        let text = self.at(0);
        let text = text.trim();
        let single = text.chars().count() == 1
            || text.strip_prefix('\\').is_some_and(|name| {
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic())
            });
        if single {
            text.to_owned()
        } else {
            format!("{{{text}}}")
        }
    }

    pub fn latex(&self) -> String {
        let word = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        match self.name.as_str() {
            "mi" | "mo" if FUNCTIONS.contains(&word.as_str()) => format!("\\{word} "),
            "mi" if word.chars().filter(|c| c.is_alphabetic()).count() > 1 => {
                format!("\\mathrm{{{word}}}")
            }
            "mi" | "mn" | "mo" => signs(&word),
            "mtext" | "ms" if word.is_empty() => " ".to_owned(),
            "mtext" | "ms" => format!("\\text{{{word}}}"),
            "mspace" => " ".to_owned(),
            "mphantom" | "annotation" | "annotation-xml" | "none" | "mprescripts" => String::new(),
            "semantics" => self.at(0),
            "mfrac" if matches!(self.setting("linethickness"), Some("0" | "0pt")) => format!(
                "\\genfrac{{}}{{}}{{0pt}}{{}}{{{}}}{{{}}}",
                self.at(0),
                self.at(1)
            ),
            "mfrac" => format!("\\frac{{{}}}{{{}}}", self.at(0).trim(), self.at(1).trim()),
            "msqrt" => format!("\\sqrt{{{}}}", self.within()),
            "mroot" => format!("\\sqrt[{}]{{{}}}", self.at(1).trim(), self.at(0).trim()),
            "msup" => format!("{}^{{{}}}", self.base(), self.at(1).trim()),
            "msub" => format!("{}_{{{}}}", self.base(), self.at(1).trim()),
            "msubsup" => format!(
                "{}_{{{}}}^{{{}}}",
                self.base(),
                self.at(1).trim(),
                self.at(2).trim()
            ),
            "munder" | "mover" | "munderover" => self.limits(),
            "mmultiscripts" => self.scripts(),
            "mfenced" => {
                let between = self.setting("separators").unwrap_or(",").trim().to_owned();
                let parts: Vec<String> = self.parts.iter().map(Self::latex).collect();
                let inside = parts.join(&signs(&between));
                fenced(
                    self.setting("open").unwrap_or("("),
                    inside.trim(),
                    self.setting("close").unwrap_or(")"),
                )
            }
            "mtable" => {
                let rows: Vec<String> = self
                    .parts
                    .iter()
                    .filter(|row| matches!(row.name.as_str(), "mtr" | "mlabeledtr"))
                    .map(|row| {
                        let cells: Vec<String> = row
                            .parts
                            .iter()
                            .map(|cell| cell.within().trim().to_owned())
                            .collect();
                        cells.join(" & ")
                    })
                    .collect();
                format!("\\begin{{matrix}} {} \\end{{matrix}}", rows.join(" \\\\ "))
            }
            "menclose" if self.setting("notation").is_some_and(|n| n.contains("box")) => {
                format!("\\boxed{{{}}}", self.within())
            }
            _ => self.within(),
        }
    }

    fn limits(&self) -> String {
        let main = self.at(0).trim().to_owned();
        let below = (self.name != "mover").then(|| self.at(1).trim().to_owned());
        let above = match self.name.as_str() {
            "mover" => Some(self.at(1).trim().to_owned()),
            "munderover" => Some(self.at(2).trim().to_owned()),
            _ => None,
        };
        let named = main
            .strip_prefix('\\')
            .is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic()));
        if named {
            let mut out = main;
            for (mark, limit) in [('_', below), ('^', above)] {
                if let Some(limit) = limit.filter(|limit| !limit.is_empty()) {
                    out.push_str(&format!("{mark}{{{limit}}}"));
                }
            }
            return out;
        }
        let mut out = main;
        if let Some(below) = below {
            out = match self.parts.get(1).map(|part| part.text.trim()) {
                Some("_" | "\u{332}" | "¯") => format!("\\underline{{{out}}}"),
                Some("⏟") => format!("\\underbrace{{{out}}}"),
                _ => format!("\\underset{{{below}}}{{{out}}}"),
            };
        }
        if let Some(above) = above {
            let sign = self.parts.last().map(|part| part.text.trim());
            let accent = match sign {
                Some("^" | "\u{302}" | "ˆ") => Some("hat"),
                Some("~" | "\u{303}" | "˜") => Some("tilde"),
                Some("¯" | "\u{304}" | "‾") => Some("bar"),
                Some("\u{305}") => Some("overline"),
                Some("˙" | "\u{307}") => Some("dot"),
                Some("¨" | "\u{308}") => Some("ddot"),
                Some("→" | "⃗") => Some("vec"),
                Some("ˇ" | "\u{30c}") => Some("check"),
                Some("˘" | "\u{306}") => Some("breve"),
                Some("⏞") => Some("overbrace"),
                _ => None,
            };
            out = match accent {
                Some(accent) => format!("\\{accent}{{{out}}}"),
                None => format!("\\overset{{{above}}}{{{out}}}"),
            };
        }
        out
    }

    fn scripts(&self) -> String {
        let mut sides = [String::new(), String::new()];
        let mut side = 0;
        let mut below = true;
        for part in self.parts.iter().skip(1) {
            if part.name == "mprescripts" {
                side = 1;
                below = true;
                continue;
            }
            let text = part.latex();
            if !text.trim().is_empty() {
                let mark = if below { '_' } else { '^' };
                sides[side].push_str(&format!("{mark}{{{}}}", text.trim()));
            }
            below = !below;
        }
        let [after, before] = sides;
        let lead = if before.is_empty() { "" } else { "{}" };
        format!("{lead}{before}{}{after}", self.base())
    }
}

fn joined(parts: &[Markup]) -> String {
    let fence = |part: &Markup, form: &str| {
        part.name == "mo"
            && (part.setting("form") == Some(form)
                || part.setting("fence") == Some("true") && part.setting("form").is_none())
    };
    if let [open, inside @ .., close] = parts
        && fence(open, "prefix")
        && fence(close, "postfix")
        && (open.setting("fence") == Some("true") || close.setting("fence") == Some("true"))
    {
        return fenced(open.text.trim(), joined(inside).trim(), close.text.trim());
    }
    parts.iter().map(Markup::latex).collect()
}
