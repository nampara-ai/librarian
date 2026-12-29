//! Deterministic recovery of printed mathematical notation from page geometry.
//!
//! Uses exact character boxes, baselines, script runs, and horizontal printer's
//! rules to recover expression trees (fractions, radicals, big-operator limits,
//! tall fences, and scripts) while keeping marginal equation labels in a
//! separate record and preserving one-to-one native word ownership.

use super::geom::union_all;
use super::text::{Ctx, set_baseline, word_baseline, word_size};
use super::{Rect, ScriptRun, Word};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::HashSet;

/// A recovered mathematical expression tree preserving printed locations and
/// word indices for every leaf.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Expr {
    Atom {
        text: String,
        word: u32,
        bbox: Rect,
    },
    Seq {
        items: Vec<Expr>,
        bbox: Rect,
    },
    Frac {
        num: Box<Expr>,
        den: Box<Expr>,
        rule: Rect,
        bbox: Rect,
    },
    Sqrt {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        index: Option<Box<Expr>>,
        body: Box<Expr>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sign_word: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rule: Option<Rect>,
        bbox: Rect,
    },
    Script {
        base: Box<Expr>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sup: Option<Box<Expr>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sub: Option<Box<Expr>>,
        bbox: Rect,
    },
    BigOp {
        op: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        word: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lower: Option<Box<Expr>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        upper: Option<Box<Expr>>,
        bbox: Rect,
    },
    Fenced {
        open: String,
        close: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open_word: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        close_word: Option<u32>,
        body: Box<Expr>,
        bbox: Rect,
    },
    Brace {
        under: bool,
        body: Box<Expr>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<Box<Expr>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        piece_words: Vec<u32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rules: Vec<Rect>,
        bbox: Rect,
    },
}

impl Expr {
    pub fn bbox(&self) -> Rect {
        match self {
            Expr::Atom { bbox, .. }
            | Expr::Seq { bbox, .. }
            | Expr::Frac { bbox, .. }
            | Expr::Sqrt { bbox, .. }
            | Expr::Script { bbox, .. }
            | Expr::BigOp { bbox, .. }
            | Expr::Fenced { bbox, .. }
            | Expr::Brace { bbox, .. } => *bbox,
        }
    }

    pub fn collect_words(&self, out: &mut Vec<u32>) {
        match self {
            Expr::Atom { word, .. } => out.push(*word),
            Expr::Seq { items, .. } => {
                for item in items {
                    item.collect_words(out);
                }
            }
            Expr::Frac { num, den, .. } => {
                num.collect_words(out);
                den.collect_words(out);
            }
            Expr::Sqrt {
                index,
                body,
                sign_word,
                ..
            } => {
                if let Some(w) = sign_word {
                    out.push(*w);
                }
                if let Some(i) = index {
                    i.collect_words(out);
                }
                body.collect_words(out);
            }
            Expr::Script { base, sup, sub, .. } => {
                base.collect_words(out);
                if let Some(s) = sub {
                    s.collect_words(out);
                }
                if let Some(s) = sup {
                    s.collect_words(out);
                }
            }
            Expr::BigOp {
                word, lower, upper, ..
            } => {
                if let Some(w) = word {
                    out.push(*w);
                }
                if let Some(l) = lower {
                    l.collect_words(out);
                }
                if let Some(u) = upper {
                    u.collect_words(out);
                }
            }
            Expr::Fenced {
                open_word,
                close_word,
                body,
                ..
            } => {
                if let Some(w) = open_word {
                    out.push(*w);
                }
                body.collect_words(out);
                if let Some(w) = close_word {
                    out.push(*w);
                }
            }
            Expr::Brace {
                body,
                note,
                piece_words,
                ..
            } => {
                out.extend(piece_words.iter().copied());
                body.collect_words(out);
                if let Some(n) = note {
                    n.collect_words(out);
                }
            }
        }
    }

    pub(crate) fn map_rects(&mut self, f: impl Fn(Rect) -> Rect + Copy) {
        match self {
            Expr::Atom { bbox, .. } => *bbox = f(*bbox),
            Expr::Seq { items, bbox } => {
                *bbox = f(*bbox);
                for item in items {
                    item.map_rects(f);
                }
            }
            Expr::Frac {
                num,
                den,
                rule,
                bbox,
            } => {
                num.map_rects(f);
                den.map_rects(f);
                *rule = f(*rule);
                *bbox = f(*bbox);
            }
            Expr::Sqrt {
                index,
                body,
                rule,
                bbox,
                ..
            } => {
                if let Some(i) = index {
                    i.map_rects(f);
                }
                body.map_rects(f);
                if let Some(r) = rule {
                    *r = f(*r);
                }
                *bbox = f(*bbox);
            }
            Expr::Script {
                base,
                sup,
                sub,
                bbox,
            } => {
                base.map_rects(f);
                if let Some(s) = sup {
                    s.map_rects(f);
                }
                if let Some(s) = sub {
                    s.map_rects(f);
                }
                *bbox = f(*bbox);
            }
            Expr::BigOp {
                lower, upper, bbox, ..
            } => {
                if let Some(l) = lower {
                    l.map_rects(f);
                }
                if let Some(u) = upper {
                    u.map_rects(f);
                }
                *bbox = f(*bbox);
            }
            Expr::Fenced { body, bbox, .. } => {
                body.map_rects(f);
                *bbox = f(*bbox);
            }
            Expr::Brace {
                body,
                note,
                rules,
                bbox,
                ..
            } => {
                body.map_rects(f);
                if let Some(n) = note {
                    n.map_rects(f);
                }
                for r in rules {
                    *r = f(*r);
                }
                *bbox = f(*bbox);
            }
        }
    }

    /// Name the words of the file again after a layout in which `sources` were single
    /// words. A leaf that stands for several of them becomes a row of leaves.
    fn rename(&mut self, sources: &[Vec<u32>], words: &[Word]) {
        let first = |id: &mut u32| *id = sources[*id as usize][0];
        let mut below: Vec<&mut Expr> = Vec::new();
        match self {
            Expr::Atom { text, word, bbox } => {
                let own = &sources[*word as usize];
                if own.len() == 1 {
                    first(word);
                    return;
                }
                let leaf = |id: &u32| Expr::Atom {
                    text: words[*id as usize].text.clone(),
                    word: *id,
                    bbox: words[*id as usize].bbox,
                };
                let whole = own.iter().map(|id| words[*id as usize].text.as_str());
                if whole.collect::<Vec<_>>().join(" ") == *text {
                    let (items, bbox) = (own.iter().map(leaf).collect(), *bbox);
                    *self = Expr::Seq { items, bbox };
                } else {
                    first(word);
                }
                return;
            }
            Expr::Seq { items, .. } => below.extend(items),
            Expr::Frac { num, den, .. } => below.extend([&mut **num, &mut **den]),
            Expr::Sqrt {
                index,
                body,
                sign_word,
                ..
            } => {
                sign_word.iter_mut().for_each(first);
                below.extend(index.as_deref_mut());
                below.push(body);
            }
            Expr::Script { base, sup, sub, .. } => {
                below.push(base);
                below.extend(sup.as_deref_mut());
                below.extend(sub.as_deref_mut());
            }
            Expr::BigOp {
                word, lower, upper, ..
            } => {
                word.iter_mut().for_each(first);
                below.extend(lower.as_deref_mut());
                below.extend(upper.as_deref_mut());
            }
            Expr::Fenced {
                open_word,
                close_word,
                body,
                ..
            } => {
                open_word.iter_mut().chain(close_word).for_each(first);
                below.push(body);
            }
            Expr::Brace {
                body,
                note,
                piece_words,
                ..
            } => {
                piece_words.iter_mut().for_each(first);
                below.push(body);
                below.extend(note.as_deref_mut());
            }
        }
        for expr in below {
            expr.rename(sources, words);
        }
    }
}

/// Marginal printed equation number, kept strictly separate from the expression
/// tree so it can never become an algebraic factor and can serve as a
/// cross-reference destination.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct EquationLabel {
    /// Literal printed label text, e.g. "(7)" or "(4.1)".
    pub text: String,
    /// Normalized identifier without outer delimiters, e.g. "7" or "4.1".
    pub key: String,
    pub bbox: Rect,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u32>,
}

/// Structured mathematical notation attached to a `Role::Formula` element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Formula {
    /// Recovered TeX notation for the expression alone (excluding any marginal label).
    pub latex: String,
    pub tree: Expr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<EquationLabel>,
    #[serde(default = "is_true")]
    pub display: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rect>,
}

impl Formula {
    pub(super) fn rename(&mut self, sources: &[Vec<u32>], words: &[Word]) {
        self.tree.rename(sources, words);
        if let Some(label) = &mut self.label {
            let own = label.words.iter().flat_map(|id| &sources[*id as usize]);
            label.words = own.copied().collect();
        }
    }

    pub(crate) fn map_rects(&mut self, f: impl Fn(Rect) -> Rect + Copy) {
        self.tree.map_rects(f);
        if let Some(label) = &mut self.label {
            label.bbox = f(label.bbox);
        }
        for rule in &mut self.rules {
            *rule = f(*rule);
        }
    }
}

fn is_true() -> bool {
    true
}

/// Internal layout atom produced before page column segmentation.
#[derive(Clone)]
pub(crate) struct FormulaNode {
    pub bbox: Rect,
    pub words: Vec<u32>,
    pub literal_text: String,
    pub font_size: f32,
    pub formula: Formula,
}

#[derive(Clone, PartialEq)]
enum RuleKind {
    Fraction,
    Radical(u32),
    Brace {
        under: bool,
        piece_words: [u32; 4],
        ext_rules: Vec<Rect>,
    },
}

#[derive(Clone)]
struct MathRule {
    rect: Rect,
    kind: RuleKind,
    band_top: f32,
    band_bottom: f32,
}

fn clean_symbol(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(*c, '\u{fe00}'..='\u{fe0f}' | '\u{2061}'..='\u{2064}'))
        .collect()
}

fn is_radical_glyph(text: &str) -> bool {
    let clean = clean_symbol(text);
    clean == "√"
}

/// Returns `Some(true)` for upward-curving horizontal brace tips (`⏞`) and
/// `Some(false)` for downward-curving tips (`⏟`).
fn horiz_brace_tip(text: &str) -> Option<bool> {
    match clean_symbol(text).as_str() {
        "⏞" => Some(true),
        "⏟" => Some(false),
        _ => None,
    }
}

fn is_big_op(text: &str) -> Option<&'static str> {
    match clean_symbol(text).as_str() {
        "∑" => Some("\\sum"),
        "∏" => Some("\\prod"),
        "∐" => Some("\\coprod"),
        "∫" => Some("\\int"),
        "∬" => Some("\\iint"),
        "∭" => Some("\\iiint"),
        "∮" => Some("\\oint"),
        "⋃" => Some("\\bigcup"),
        "⋂" => Some("\\bigcap"),
        "⋁" => Some("\\bigvee"),
        "⋀" => Some("\\bigwedge"),
        "⨆" => Some("\\bigsqcup"),
        "⨄" => Some("\\biguplus"),
        "⨀" => Some("\\bigodot"),
        "⨁" | "⊕" => Some("\\bigoplus"),
        "⨂" | "⊗" => Some("\\bigotimes"),
        "lim" => Some("\\lim"),
        "sup" => Some("\\sup"),
        "inf" => Some("\\inf"),
        "max" => Some("\\max"),
        "min" => Some("\\min"),
        _ => None,
    }
}

fn is_currency(text: &str) -> bool {
    text.starts_with(['$', '€', '£', '¥', '₹']) || text.ends_with(['$', '€', '£', '¥', '₹'])
}

const MATH_FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "arcsin", "arccos", "arctan",
    "exp", "log", "ln", "lg", "lim", "sup", "inf", "max", "min", "det", "dim", "ker", "arg", "deg",
    "gcd", "hom", "mod", "Re", "Im", "Tr", "tr", "diag", "sgn", "Var", "Cov", "Pr", "dt", "dx",
    "dy", "dz", "du", "dv", "dr", "ds",
];

fn is_prose_word(text: &str) -> bool {
    prose_words(text) > 0
}

/// The text of a word without its raised and lowered parts. A name such as the "max" of
/// a variable is no word of a sentence.
fn spoken(word: &Word) -> String {
    let own = |at: usize| {
        let run = |run: &ScriptRun| (run.start as usize..run.end as usize).contains(&at);
        !word.scripts.iter().any(run)
    };
    let letters = word.text.char_indices().filter(|(at, _)| own(*at));
    letters.map(|(_, c)| c).collect()
}

/// How many words of a language, in any script, a word of the page holds.
fn prose_words(text: &str) -> usize {
    let wide =
        |c: char| matches!(u32::from(c), 0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af);
    let styled = |c: char| matches!(u32::from(c), 0x1d400..=0x1d7ff);
    let lost = |c: char| c == char::REPLACEMENT_CHARACTER;
    let runs = text.split(|c: char| !(c.is_alphabetic() || lost(c)) || styled(c));
    let spelled = |run: &&str| {
        let letters = run.chars().count();
        // Names of variables such as NPV or RMSE are short and in capitals.
        let name = letters <= 4 && run.chars().all(char::is_uppercase);
        letters >= 3 && !name && !MATH_FUNCTIONS.contains(run)
    };
    // Scripts without blanks run a sentence together.
    let count = |run: &str| match run.chars().filter(|c| wide(*c)).count() {
        0 => 1,
        letters => letters.div_ceil(3),
    };
    let long = runs.filter(spelled).map(count);
    long.sum()
}

/// Parse a marginal equation tag like "(7)", "(4.1)", "(A.2)", "(3a)", "[12]".
/// Rejects bare digits (which can be page numbers or matrix entries).
pub(crate) fn parse_equation_label(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let inner = trimmed
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .or_else(|| trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')))?;
    let inner = inner.trim();
    if inner.is_empty() || inner.len() > 10 {
        return None;
    }
    if !inner.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    if !inner
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '\''))
    {
        return None;
    }
    // Reject obvious dates or ratios like (12/27/2026) already blocked by '/',
    // and reject 4-digit years like (2026) unless dotted like (2.1).
    if inner.len() == 4
        && inner.chars().all(|c| c.is_ascii_digit())
        && inner
            .parse::<u32>()
            .is_ok_and(|y| (1900..=2100).contains(&y))
    {
        return None;
    }
    Some(inner.to_owned())
}

/// The number of a label with its name, like "Eq.3", "(Eq.3)" or "Equation(3)".
fn named_label(joined: &str) -> Option<String> {
    let whole = joined.strip_prefix('(').and_then(|s| s.strip_suffix(')'));
    let whole = whole.unwrap_or(joined);
    let names = ["Equation", "Eqn.", "Eqn", "Eq.", "Eq"];
    let number = names.iter().find_map(|name| whole.strip_prefix(name))?;
    let bare = number.starts_with(|c: char| c.is_ascii_digit());
    let own = if bare {
        format!("({number})")
    } else {
        number.to_owned()
    };
    parse_equation_label(&own)
}

/// Signs that stand level with a fraction bar beside it.
fn relates(c: char) -> bool {
    matches!(
        c,
        '=' | '+'
            | '−'
            | '±'
            | '∓'
            | '×'
            | '⋅'
            | '·'
            | '∙'
            | '÷'
            | '<'
            | '>'
            | '≤'
            | '≥'
            | '⩽'
            | '⩾'
            | '≈'
            | '≜'
            | '≔'
            | '≃'
            | '≅'
            | '≡'
            | '≠'
            | '∼'
            | '∝'
            | '→'
            | '⇒'
            | '⇔'
            | '∈'
    )
}

/// Whether a font holds nothing but the letters and signs of formulas.
pub fn formula_font(name: &str) -> bool {
    const FONTS: [&str; 28] = [
        "hyhwpeq",
        "hancomeqn",
        "cmmi",
        "cmsy",
        "cmex",
        "cmbsy",
        "eufm",
        "eusm",
        "msam",
        "msbm",
        "mtmi",
        "mtsy",
        "mtex",
        "rmtmi",
        "lmmath",
        "latinmodernmath",
        "stixmath",
        "stixtwomath",
        "xitsmath",
        "cambriamath",
        "mathematicalpi",
        "mtextra",
        "txsy",
        "txmi",
        "txex",
        "pxsy",
        "pxmi",
        "asanamath",
    ];
    let name = name.rsplit('+').next().unwrap_or(name);
    let name: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    let name = name.to_ascii_lowercase();
    FONTS.iter().any(|font| name.starts_with(font))
}

/// Whether a sign of mathematics stands beside a rule at its own height. The line of
/// an underlined text runs between two lines, where no sign stands.
pub(super) fn level_sign(page: &super::PageInput, rule: &Rect, rules: &[Rect]) -> bool {
    let mut span = *rule;
    let mut size = 0.0f32;
    let near = |span: &Rect, r: &Rect, reach: f32| {
        r.x <= span.right() + reach && r.right() >= span.x - reach
    };
    let mut level: Vec<&Word> = page
        .words
        .iter()
        .filter(|w| {
            let outside = w.bbox.right() <= rule.x + 1.0 || w.bbox.x >= rule.right() - 1.0;
            let high = (w.bbox.cy() - rule.cy()).abs() <= 0.3 * word_size(w);
            outside && high && !w.rotated && !w.hidden
        })
        .collect();
    let mut bars: Vec<&Rect> = rules
        .iter()
        .filter(|r| (r.cy() - rule.cy()).abs() <= 1.0 && (r.x - rule.x).abs() > 1.0)
        .collect();
    loop {
        let at = level
            .iter()
            .position(|w| near(&span, &w.bbox, 2.0 * word_size(w)));
        if let Some(at) = at {
            let word = level.swap_remove(at);
            let text = word.text.trim();
            let sign = match word.bbox.cx() < rule.cx() {
                true => text.chars().next_back(),
                false => text.chars().next(),
            };
            // Typed rows of equals signs are lines.
            let row = text.chars().count() > 2 && text.chars().all(relates);
            if sign.is_some_and(relates) && !row {
                return true;
            }
            size = size.max(word_size(word));
            span = span.union(&word.bbox);
            continue;
        }
        match bars.iter().position(|r| near(&span, r, 2.0 * size)) {
            Some(at) => span = span.union(bars.swap_remove(at)),
            None => return false,
        }
    }
}

/// Whether the words over and under a rule are letters, numbers and signs, and some of
/// them can only belong to a formula.
fn symbolic(ctx: &Ctx, words: &[(u32, &Word)]) -> bool {
    let telling = |id: u32, w: &Word| {
        let chars: Vec<char> = w.text.chars().collect();
        let font = ctx.font(id);
        let letter = |c: char| c.is_alphabetic() && !c.is_uppercase() || c.is_ascii_uppercase();
        let value = |c: &char| c.is_alphanumeric() || matches!(c, '(' | ')' | '[' | ']' | '|');
        let inner = |k: usize| k > 0 && value(&chars[k - 1]) && chars.get(k + 1).is_some_and(value);
        chars
            .iter()
            .any(|c| matches!(u32::from(*c), 0x1d400..=0x1d7ff))
            || chars.iter().copied().any(letter) && font.is_some_and(|f| formula_font(&f.name))
            || chars.len() == 1 && letter(chars[0]) && font.is_some_and(|f| f.italic)
            || (0..chars.len()).any(|k| relates(chars[k]) && chars[k] != '·' && inner(k))
    };
    words.iter().all(|(_, w)| !is_prose_word(&w.text))
        && words.iter().any(|(id, w)| telling(*id, w))
}

fn overlaps_any(r: &Rect, boxes: &[Rect]) -> bool {
    let padded = r.grow(1.5);
    boxes.iter().any(|b| b.intersection_area(&padded) > 0.0)
}

/// Classify candidate horizontal rules and brace assemblies on a page into
/// horizontal braces, radical vincula, and fraction bars, recording doubts
/// whenever brace geometry or bare-rule prose annotations are ambiguous.
fn find_math_rules(
    ctx: &Ctx,
    available: &[bool],
    table_boxes: &[Rect],
    figures: &[Rect],
) -> (Vec<MathRule>, Vec<Rect>) {
    let page = ctx.page;
    let body = ctx.stats.body.max(6.0);
    // Some PDF producers (dvips, ps2pdf, MathType) emit fraction bars and
    // radical vincula as 1px-tall bitmap images or thin filled rectangles
    // instead of stroked vector paths. Include those thin horizontal rules here.
    let mut rules: Vec<Rect> = page
        .rules
        .iter()
        .chain(page.images.iter().filter(|r| r.h > 0.0 && r.h <= 1.8))
        .chain(page.fills.iter().filter(|r| r.h > 0.0 && r.h <= 1.8))
        .copied()
        .filter(|r| {
            r.finite()
                && r.h <= 2.5
                && r.w >= 2.8
                && r.w <= 0.72 * page.width
                && !overlaps_any(r, table_boxes)
                && !overlaps_any(r, figures)
        })
        .collect();
    // Deduplicate nearly identical rules drawn twice.
    rules.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    rules.dedup_by(|a, b| {
        (a.y - b.y).abs() <= 0.8 && (a.x - b.x).abs() <= 1.0 && (a.w - b.w).abs() <= 1.0
    });

    let avail_words: Vec<(u32, &Word)> = (0..page.words.len() as u32)
        .filter(|&i| available[i as usize])
        .map(|i| (i, &page.words[i as usize]))
        .collect();

    let mut out = Vec::new();
    let mut rule_doubts = Vec::new();
    let mut brace_consumed = vec![false; rules.len()];
    let mut radical_rule = vec![false; rules.len()];

    // Pass 1: Detect horizontal brace assemblies (\underbrace / \overbrace) from
    // horizontal brace corner pieces (`⏞`, `⏟`) and consume any extension rules
    // lying between them so they can never be misread as fraction bars.
    let mut brace_pieces: Vec<(u32, &Word, bool)> = avail_words
        .iter()
        .filter_map(|&(id, w)| {
            if overlaps_any(&w.bbox, table_boxes) || overlaps_any(&w.bbox, figures) {
                return None;
            }
            horiz_brace_tip(&w.text).map(|up| (id, w, up))
        })
        .collect();
    brace_pieces.sort_by(|a, b| {
        a.1.bbox
            .cy()
            .total_cmp(&b.1.bbox.cy())
            .then(a.1.bbox.x.total_cmp(&b.1.bbox.x))
    });
    let mut piece_bands: Vec<Vec<(u32, &Word, bool)>> = Vec::new();
    for piece in brace_pieces {
        match piece_bands.last_mut() {
            Some(band) if (piece.1.bbox.cy() - band[0].1.bbox.cy()).abs() <= 0.42 * body => {
                band.push(piece);
            }
            _ => piece_bands.push(vec![piece]),
        }
    }
    let mut stray_pieces: Vec<(u32, &Word)> = Vec::new();
    for mut band in piece_bands {
        band.sort_by(|a, b| a.1.bbox.x.total_cmp(&b.1.bbox.x));
        let mut i = 0;
        while i < band.len() {
            if i + 3 < band.len() {
                let p = [&band[i], &band[i + 1], &band[i + 2], &band[i + 3]];
                let under = p[0].2 && !p[1].2 && !p[2].2 && p[3].2;
                let over = !p[0].2 && p[1].2 && p[2].2 && !p[3].2;
                if under || over {
                    let mut brect = p[0]
                        .1
                        .bbox
                        .union(&p[1].1.bbox)
                        .union(&p[2].1.bbox)
                        .union(&p[3].1.bbox);
                    let mut ext_rules = Vec::new();
                    for (ri, r) in rules.iter().enumerate() {
                        if !brace_consumed[ri]
                            && (r.cy() - brect.cy()).abs() <= 0.65 * body
                            && r.x >= brect.x - 0.35 * body
                            && r.right() <= brect.right() + 0.35 * body
                        {
                            brace_consumed[ri] = true;
                            ext_rules.push(*r);
                            brect = brect.union(r);
                        }
                    }
                    let slack = 0.45 * body;
                    let mut top = brect.y;
                    let mut bottom = brect.bottom();
                    let above_reach = if under { 1.45 * body } else { 1.15 * body };
                    let below_reach = if under { 1.15 * body } else { 1.45 * body };
                    for &(wid, w) in &avail_words {
                        if p.iter().any(|q| q.0 == wid) {
                            continue;
                        }
                        if w.bbox.cx() < brect.x - slack || w.bbox.cx() > brect.right() + slack {
                            continue;
                        }
                        if w.bbox.cy() < brect.cy() && brect.y - w.bbox.bottom() <= above_reach {
                            top = top.min(w.bbox.y);
                        } else if w.bbox.cy() > brect.cy()
                            && w.bbox.y - brect.bottom() <= below_reach
                        {
                            bottom = bottom.max(w.bbox.bottom());
                        }
                    }
                    out.push(MathRule {
                        rect: brect,
                        kind: RuleKind::Brace {
                            under,
                            piece_words: [p[0].0, p[1].0, p[2].0, p[3].0],
                            ext_rules,
                        },
                        band_top: top,
                        band_bottom: bottom,
                    });
                    i += 4;
                    continue;
                }
            }
            stray_pieces.push((band[i].0, band[i].1));
            i += 1;
        }
    }
    // Any horizontal rule abutting an incomplete/stray horizontal brace piece
    // must NOT be promoted into a fraction; flag the region as doubtful.
    for (ri, rule) in rules.iter().enumerate() {
        if brace_consumed[ri] {
            continue;
        }
        let abuts_stray = stray_pieces.iter().find(|(_, w)| {
            (w.bbox.cy() - rule.cy()).abs() <= 0.7 * body
                && ((w.bbox.right() - rule.x).abs() <= 0.55 * body
                    || (w.bbox.x - rule.right()).abs() <= 0.55 * body
                    || (w.bbox.cx() >= rule.x - 0.3 * body
                        && w.bbox.cx() <= rule.right() + 0.3 * body))
        });
        if let Some((_, piece_word)) = abuts_stray {
            brace_consumed[ri] = true;
            rule_doubts.push(rule.union(&piece_word.bbox));
        }
    }

    // Pass 2: Classify radical vincula FIRST so a radical overbar inside a
    // denominator (e.g. `\frac{1}{\sqrt{w}}`) never blocks the enclosing fraction bar.
    // Match at most one vinculum per `√` glyph, requiring the bar to begin past the
    // left half of the radical sign so an enclosing fraction bar above `√` is never
    // mistaken for its vinculum.
    for &(sign_id, sign_word) in &avail_words {
        if !is_radical_glyph(&sign_word.text)
            || overlaps_any(&sign_word.bbox, table_boxes)
            || overlaps_any(&sign_word.bbox, figures)
        {
            continue;
        }
        let best_rule = rules
            .iter()
            .enumerate()
            .filter(|&(ri, rule)| {
                !brace_consumed[ri]
                    && !radical_rule[ri]
                    && rule.x >= sign_word.bbox.x + 0.45 * sign_word.bbox.w
                    && rule.x <= sign_word.bbox.right() + 0.55 * body
                    && (rule.cy() - sign_word.bbox.y).abs() <= 0.45 * body
                    && sign_word.bbox.bottom() >= rule.cy() + 0.35 * body
            })
            .min_by(|(_, a), (_, b)| {
                let score_a =
                    (a.x - sign_word.bbox.right()).abs() + 2.0 * (a.cy() - sign_word.bbox.y).abs();
                let score_b =
                    (b.x - sign_word.bbox.right()).abs() + 2.0 * (b.cy() - sign_word.bbox.y).abs();
                score_a.total_cmp(&score_b)
            });

        if let Some((ri, rule)) = best_rule {
            let slack = (0.4 * body).min(0.45 * rule.w + 1.5);
            let radicand: Vec<&Word> = avail_words
                .iter()
                .filter(|&&(id, w)| {
                    id != sign_id
                        && w.bbox.cy() > rule.cy()
                        && w.bbox.cy() <= sign_word.bbox.bottom() + 0.45 * body
                        && w.bbox.cx() >= rule.x - slack
                        && w.bbox.cx() <= rule.right() + slack
                })
                .map(|(_, w)| *w)
                .collect();
            if !radicand.is_empty() {
                let top = rule.cy().min(sign_word.bbox.y);
                let bottom = radicand
                    .iter()
                    .map(|w| w.bbox.bottom())
                    .fold(sign_word.bbox.bottom(), f32::max);
                radical_rule[ri] = true;
                out.push(MathRule {
                    rect: *rule,
                    kind: RuleKind::Radical(sign_id),
                    band_top: top,
                    band_bottom: bottom,
                });
            }
        }
    }

    // Pass 3: Classify remaining horizontal rules as mathematical fraction bars.
    let mut open: Vec<MathRule> = Vec::new();
    let mut open_doubts: Vec<Rect> = Vec::new();
    for (ri, rule) in rules.iter().enumerate() {
        if brace_consumed[ri] || radical_rule[ri] {
            continue;
        }
        // Reject horizontal edges of chart bars or shaded panels.
        let touches_fill_bar = page.fills.iter().any(|f| {
            f.h >= 3.5
                && f.w >= 3.5
                && f.overlap_x(rule) >= 0.5 * f.w.min(rule.w)
                && ((f.y - rule.cy()).abs() <= 2.0 || (f.bottom() - rule.cy()).abs() <= 2.0)
        });
        if touches_fill_bar {
            continue;
        }
        // Reject horizontal chart gridlines and ruled-form stacks (>= 3 wide aligned parallel rules).
        let is_gridline_stack = rule.w >= 0.35 * page.width
            && rules
                .iter()
                .filter(|other| (other.x - rule.x).abs() <= 4.0 && (other.w - rule.w).abs() <= 4.0)
                .count()
                >= 3;
        if is_gridline_stack {
            continue;
        }
        let slack = (0.45 * body).min(0.45 * rule.w + 1.5);
        // Find immediate words above and below the rule within its horizontal reach.
        let mut above: Vec<&Word> = Vec::new();
        let mut below: Vec<&Word> = Vec::new();
        let mut around: Vec<(u32, &Word)> = Vec::new();
        for &(id, w) in &avail_words {
            if horiz_brace_tip(&w.text).is_some() {
                continue;
            }
            if w.bbox.overlap_x(rule) <= 0.45 * w.bbox.w.max(0.1) {
                continue;
            }
            let em = word_size(w).max(body * 0.6);
            if w.bbox.cy() < rule.cy() && rule.cy() - w.bbox.bottom() <= 1.25 * em {
                // Stop if another non-radical, non-brace horizontal rule lies strictly between w and rule.
                let blocked = rules.iter().enumerate().any(|(oi, other)| {
                    !radical_rule[oi]
                        && !brace_consumed[oi]
                        && other.cy() > w.bbox.cy()
                        && other.cy() < rule.cy() - 0.5
                        && other.overlap_x(&w.bbox) > 0.3 * w.bbox.w
                });
                if !blocked {
                    above.push(w);
                    around.push((id, w));
                }
            } else if w.bbox.cy() > rule.cy() && w.bbox.y - rule.cy() <= 1.25 * em {
                let blocked = rules.iter().enumerate().any(|(oi, other)| {
                    if radical_rule[oi]
                        || brace_consumed[oi]
                        || other.cy() <= rule.cy() + 0.5
                        || other.cy() >= w.bbox.cy()
                        || other.overlap_x(&w.bbox) <= 0.3 * w.bbox.w
                    {
                        return false;
                    }
                    // A thin overbar directly above a symbol (e.g. `\bar{X}` in `\frac{SD}{\bar{X}}`)
                    // has no words between `rule` and `other`; only a nested fraction bar with a
                    // numerator strictly between `rule` and `other` blocks `w`.
                    avail_words.iter().any(|(_, mid)| {
                        mid.bbox.cy() > rule.cy()
                            && mid.bbox.cy() < other.cy()
                            && mid.bbox.overlap_x(other) > 0.3 * mid.bbox.w.max(0.1)
                    })
                });
                if !blocked {
                    below.push(w);
                    around.push((id, w));
                }
            }
        }
        if above.is_empty() || below.is_empty() {
            continue;
        }
        // Reject currency/ledger entries.
        if above.iter().chain(&below).any(|w| is_currency(&w.text)) {
            continue;
        }
        // Keep only the tightest baseline layer immediately above and immediately below
        // when checking horizontal containment and prose-underline rejection.
        let foot = |w: &Word| match towers(w, body) {
            true => w.bbox.cy() + 0.25 * body,
            false => set_baseline(w),
        };
        let num_base = above.iter().map(|w| foot(w)).fold(f32::MIN, f32::max);
        let den_base = below.iter().map(|w| foot(w)).fold(f32::MAX, f32::min);
        let mut near_above: Vec<&Word> = above
            .iter()
            .copied()
            .filter(|w| (num_base - foot(w)).abs() <= 0.65 * body)
            .collect();
        let mut near_below: Vec<&Word> = below
            .iter()
            .copied()
            .filter(|w| (foot(w) - den_base).abs() <= 0.65 * body)
            .collect();
        if near_above.is_empty() || near_below.is_empty() {
            continue;
        }
        // Reject tabular/chart rows of bare space-separated numbers (e.g. `21  16` over `9`
        // or `2  2  1` over `5  2  1`) while preserving single decimal numbers split across
        // fonts (e.g. `5`, `.`, `6` in `\frac{5.6}{k}`).
        near_above.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        near_below.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        let chart_numbers = |ws: &[&Word]| {
            if ws.len() < 2
                || !ws.iter().all(|w| {
                    w.text
                        .chars()
                        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '%'))
                })
            {
                return false;
            }
            let mut clusters = 1usize;
            for pair in ws.windows(2) {
                let gap = pair[1].bbox.x - pair[0].bbox.right();
                let decimal_join =
                    (pair[0].text == "." || pair[1].text == ".") && gap < 0.35 * body;
                if !decimal_join && gap >= 0.35 * body {
                    clusters += 1;
                }
            }
            clusters >= 2
        };
        let wide_gap = |ws: &[&Word], mult: f32| {
            ws.windows(2)
                .any(|p| p[1].bbox.x - p[0].bbox.right() > mult * body)
        };
        if chart_numbers(&near_above)
            || chart_numbers(&near_below)
            || (wide_gap(&near_above, 2.2) && wide_gap(&near_below, 2.2))
            || (rule.w > 8.0 * body && (wide_gap(&near_above, 3.5) || wide_gap(&near_below, 3.5)))
        {
            continue;
        }

        // Check horizontal containment: neither numerator nor denominator may
        // overhang the rule substantially.
        let span = |ws: &[&Word]| {
            let l = ws.iter().map(|w| w.bbox.x).fold(f32::MAX, f32::min);
            let r = ws.iter().map(|w| w.bbox.right()).fold(f32::MIN, f32::max);
            (l, r)
        };
        let (nl, nr) = span(&near_above);
        let (dl, dr) = span(&near_below);
        if nl < rule.x - slack
            || nr > rule.right() + slack
            || dl < rule.x - slack
            || dr > rule.right() + slack
        {
            continue;
        }
        // Coverage: at least one side must span a meaningful share of the rule
        // (measure the full above/below extent so a tall numerator with a narrow
        // lower limit like `\sum_{i=1}^n X_i` over `n` still counts its full width).
        let (al, ar) = span(&above);
        let (bl, br) = span(&below);
        let max_w = (ar - al).max(br - bl);
        if max_w < 0.38 * rule.w && rule.w - max_w > 1.4 * body {
            continue;
        }
        // Reject underlines above ordinary prose lines: if the denominator's
        // baseline continues nearby outside the rule with >= 2 multi-letter prose
        // words (within the same column, not across a two-column gutter), the rule
        // is underlining the line above, not dividing a fraction.
        let prose_outside_below = avail_words
            .iter()
            .filter(|(_, w)| {
                (set_baseline(w) - den_base).abs() <= 0.3 * body
                    && (w.bbox.right() < rule.x - slack || w.bbox.x > rule.right() + slack)
                    && (w.bbox.cx() - rule.cx()).abs() <= 0.38 * page.width
                    && is_prose_word(&w.text)
            })
            .count();
        if prose_outside_below >= 2 {
            continue;
        }
        let prose_above = near_above.iter().filter(|w| is_prose_word(&w.text)).count();
        let prose_below = near_below.iter().filter(|w| is_prose_word(&w.text)).count();
        if prose_above >= 3 && prose_below >= 3 {
            continue;
        }

        // An underlined line above another one looks the same. The signs beside
        // the bar or the parts themselves have to show that it divides.
        let firm = level_sign(page, rule, &rules) || symbolic(ctx, &around);

        // Degraded bare-rule annotation check: if the numerator is purely
        // mathematical and the denominator is set in smaller script-size type
        // containing a non-math prose label (e.g. `k copies` or `n terms` under
        // a degraded/unbraced rule), flag explicit doubt instead of asserting a
        // confident division.
        let max_above_sz = near_above
            .iter()
            .map(|w| word_size(w))
            .fold(0.0f32, f32::max);
        let max_below_sz = near_below
            .iter()
            .map(|w| word_size(w))
            .fold(0.0f32, f32::max);
        if prose_above == 0
            && prose_below >= 1
            && max_below_sz > 0.0
            && max_below_sz <= 0.85 * max_above_sz
        {
            let top = above.iter().map(|w| w.bbox.y).fold(rule.cy(), f32::min);
            let bottom = below
                .iter()
                .map(|w| w.bbox.bottom())
                .fold(rule.cy(), f32::max);
            open_doubts.push(Rect::from_edges(rule.x, top, rule.right(), bottom));
        }

        let top = above.iter().map(|w| w.bbox.y).fold(rule.cy(), f32::min);
        let bottom = below
            .iter()
            .map(|w| w.bbox.bottom())
            .fold(rule.cy(), f32::max);
        let found = MathRule {
            rect: *rule,
            kind: RuleKind::Fraction,
            band_top: top,
            band_bottom: bottom,
        };
        match firm {
            true => out.push(found),
            false => open.push(found),
        }
    }
    // A bar inside a formula divides like the one around it, and the other way round.
    let holds = |one: &MathRule, other: &MathRule| {
        other.rect.x >= one.rect.x - 1.0
            && other.rect.right() <= one.rect.right() + 1.0
            && other.rect.cy() >= one.band_top - 0.3 * body
            && other.rect.cy() <= one.band_bottom + 0.3 * body
    };
    while let Some(at) = open.iter().position(|rule| {
        out.iter()
            .any(|firm| holds(firm, rule) || holds(rule, firm))
    }) {
        out.push(open.swap_remove(at));
    }
    rule_doubts.extend(open_doubts.into_iter().filter(|doubt| {
        out.iter()
            .any(|rule| doubt.overlap_x(&rule.rect) > 0.0 && doubt.overlap_y(&rule.rect) > 0.0)
    }));
    (out, rule_doubts)
}

/// Detect whether a page has a two-column vertical gutter so displayed formulas
/// in one column never swallow prose or headings from the adjacent column.
fn detect_page_columns(page: &super::PageInput, available: &[bool], body: f32) -> Vec<(f32, f32)> {
    let min_y = 0.08 * page.height;
    let max_y = 0.92 * page.height;
    let body_words: Vec<&Word> = page
        .words
        .iter()
        .enumerate()
        .filter(|&(i, w)| {
            available[i] && !w.rotated && w.bbox.cy() >= min_y && w.bbox.cy() <= max_y
        })
        .map(|(_, w)| w)
        .collect();
    if body_words.len() < 24 || page.width < 20.0 * body {
        return vec![(0.0, page.width)];
    }
    let scan_lo = (0.35 * page.width).floor() as i32;
    let scan_hi = (0.65 * page.width).ceil() as i32;
    let step = 2i32;
    let mut best: Option<(f32, f32)> = None;
    let mut cur_start: Option<f32> = None;
    let mut x = scan_lo;
    while x <= scan_hi {
        let xf = x as f32;
        let crosses = body_words
            .iter()
            .filter(|w| w.bbox.x < xf && w.bbox.right() > xf)
            .count();
        if crosses <= 1 {
            if cur_start.is_none() {
                cur_start = Some(xf);
            }
        } else if let Some(s) = cur_start.take() {
            let e = (x - step) as f32;
            if best.is_none_or(|(bs, be)| (e - s) > (be - bs)) {
                best = Some((s, e));
            }
        }
        x += step;
    }
    if let Some(s) = cur_start {
        let e = scan_hi as f32;
        if best.is_none_or(|(bs, be)| (e - s) > (be - bs)) {
            best = Some((s, e));
        }
    }
    if let Some((gx0, gx1)) = best
        && gx1 - gx0 >= 1.0 * body
    {
        let left_cnt = body_words
            .iter()
            .filter(|w| w.bbox.right() <= gx0 + 2.0)
            .count();
        let right_cnt = body_words.iter().filter(|w| w.bbox.x >= gx1 - 2.0).count();
        if left_cnt >= 12 && right_cnt >= 12 {
            let mid = 0.5 * (gx0 + gx1);
            return vec![(0.0, mid), (mid, page.width)];
        }
    }
    vec![(0.0, page.width)]
}

fn has_math_relation(text: &str) -> bool {
    text.contains(":=")
        || text.chars().any(|c| {
            matches!(
                c,
                '=' | '≤'
                    | '≥'
                    | '⩽'
                    | '⩾'
                    | '≈'
                    | '≡'
                    | '≠'
                    | '→'
                    | '↦'
                    | '∈'
                    | '⊂'
                    | '⊆'
                    | '∝'
                    | '<'
                    | '>'
            )
        })
}

/// Detect displayed mathematical formulas on a page and claim their words
/// (and any attached marginal equation numbers) before column segmentation. The second
/// list has the areas of formulas that could not be put together with certainty.
pub(crate) fn extract_display_formulas(
    ctx: &Ctx,
    available: &mut [bool],
    taken: &mut [bool],
    table_boxes: &[Rect],
    figures: &[Rect],
) -> (Vec<FormulaNode>, Vec<Rect>) {
    let page = ctx.page;
    let body = ctx.stats.body.max(6.0);
    let (math_rules, rule_doubts) = find_math_rules(ctx, available, table_boxes, figures);
    let columns = detect_page_columns(page, available, body);
    let col_for_rect = |r: &Rect| -> usize {
        if columns.len() == 2 {
            if r.right() <= columns[0].1 + 0.5 * body {
                return 0;
            }
            if r.x >= columns[1].0 - 0.5 * body {
                return 1;
            }
        }
        columns.len()
    };
    let col_bounds = |col_idx: usize| -> (f32, f32) {
        if col_idx < columns.len() {
            columns[col_idx]
        } else {
            (0.0, page.width)
        }
    };

    // Anchor display equations on horizontal rules, rule doubts, tall display
    // big-operators, and numbered linear equations carrying a marginal tag.
    let mut anchor_bands: Vec<(usize, f32, f32, Rect)> = Vec::new();
    for mr in &math_rules {
        let bbox = Rect::from_edges(mr.rect.x, mr.band_top, mr.rect.right(), mr.band_bottom);
        anchor_bands.push((col_for_rect(&bbox), mr.band_top, mr.band_bottom, bbox));
    }
    for rd in &rule_doubts {
        anchor_bands.push((
            col_for_rect(rd),
            rd.y - 0.5 * body,
            rd.bottom() + 0.5 * body,
            *rd,
        ));
    }
    for (id, w) in page.words.iter().enumerate() {
        if !available[id] || w.rotated {
            continue;
        }
        // Words such as "max" are also headings.
        if is_big_op(&w.text).is_some()
            && !w.text.chars().any(char::is_alphabetic)
            && w.bbox.h >= 1.45 * body
            && !overlaps_any(&w.bbox, table_boxes)
            && !overlaps_any(&w.bbox, figures)
        {
            anchor_bands.push((
                col_for_rect(&w.bbox),
                w.bbox.y - 0.65 * body,
                w.bbox.bottom() + 0.65 * body,
                w.bbox,
            ));
        }
    }

    // Also anchor standalone numbered linear display equations (e.g. `y = Ax + b  (1)`
    // or `x_i = (a_+ + a_-)/2  (A-6)`) inside each column when they carry a verified
    // margin-separated equation label and an algebraic relation.
    for (col_idx, &(col_x0, col_x1)) in columns.iter().enumerate() {
        let mut col_words: Vec<u32> = (0..page.words.len() as u32)
            .filter(|&id| {
                if !available[id as usize] {
                    return false;
                }
                let w = &page.words[id as usize];
                !w.rotated
                    && w.bbox.cx() >= col_x0
                    && w.bbox.cx() <= col_x1
                    && !overlaps_any(&w.bbox, table_boxes)
                    && !overlaps_any(&w.bbox, figures)
            })
            .collect();
        col_words.sort_by(|a, b| {
            page.words[*a as usize]
                .bbox
                .cy()
                .total_cmp(&page.words[*b as usize].bbox.cy())
                .then(
                    page.words[*a as usize]
                        .bbox
                        .x
                        .total_cmp(&page.words[*b as usize].bbox.x),
                )
        });
        let mut lines: Vec<(f32, Vec<u32>)> = Vec::new();
        for id in col_words {
            let cy = page.words[id as usize].bbox.cy();
            match lines.last_mut() {
                Some((lcy, ws)) if (cy - *lcy).abs() <= 0.48 * body => ws.push(id),
                _ => lines.push((cy, vec![id])),
            }
        }
        for (_, mut line_words) in lines {
            if !(2..=28).contains(&line_words.len()) {
                continue;
            }
            line_words.sort_by(|a, b| {
                page.words[*a as usize]
                    .bbox
                    .x
                    .total_cmp(&page.words[*b as usize].bbox.x)
            });
            let (label, expr_words) = extract_marginal_label(page, &line_words, body, None);
            if label.is_none() || expr_words.len() < 2 {
                continue;
            }
            let first_txt = page.words[expr_words[0] as usize].text.as_str();
            if matches!(
                first_txt,
                "Table" | "Figure" | "Fig." | "Section" | "Sec." | "Note" | "NOTE" | "Step"
            ) {
                continue;
            }
            let prose_cnt = expr_words
                .iter()
                .filter(|&&id| is_prose_word(&page.words[id as usize].text))
                .count();
            let has_rel = expr_words
                .iter()
                .any(|&id| has_math_relation(&page.words[id as usize].text));
            let has_curr = expr_words
                .iter()
                .any(|&id| is_currency(&page.words[id as usize].text));
            if prose_cnt > 2 || !has_rel || has_curr {
                continue;
            }
            let lbox = union_all(line_words.iter().map(|&id| page.words[id as usize].bbox));
            // Skip if already covered by a 2D anchor band in this column.
            let covered = anchor_bands.iter().any(|&(ac, at, ab, _)| {
                (ac == col_idx || ac == columns.len())
                    && lbox.cy() >= at - 0.2 * body
                    && lbox.cy() <= ab + 0.2 * body
            });
            if !covered {
                anchor_bands.push((col_idx, lbox.y, lbox.bottom(), lbox));
            }
        }
    }

    if anchor_bands.is_empty() {
        return (Vec::new(), Vec::new());
    }

    // Merge overlapping vertical anchor bands within the same column into
    // distinct display-equation rows.
    anchor_bands.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut bands: Vec<(usize, f32, f32)> = Vec::new();
    for (col_idx, top, bottom, _) in anchor_bands {
        match bands.last_mut() {
            Some((cur_col, cur_top, cur_bottom))
                if *cur_col == col_idx && top <= *cur_bottom + 0.05 * body =>
            {
                *cur_top = cur_top.min(top);
                *cur_bottom = cur_bottom.max(bottom);
            }
            _ => bands.push((col_idx, top, bottom)),
        }
    }

    let mut nodes = Vec::new();
    let mut refused = Vec::new();
    for (col_idx, mut top, mut bottom) in bands {
        let (col_x0, col_x1) = col_bounds(col_idx);
        let col_w = col_x1 - col_x0;
        // Expand band vertically to cover tall delimiters or nested subexpressions
        // inside this column whose center lies inside [top, bottom].
        let mut changed = true;
        while changed {
            changed = false;
            for (id, w) in page.words.iter().enumerate() {
                if !available[id] || w.rotated || w.bbox.cx() < col_x0 || w.bbox.cx() > col_x1 {
                    continue;
                }
                if w.bbox.cy() >= top - 0.15 * body && w.bbox.cy() <= bottom + 0.15 * body {
                    if w.bbox.y < top - 0.01 && top - w.bbox.y <= 0.9 * body {
                        top = w.bbox.y;
                        changed = true;
                    }
                    if w.bbox.bottom() > bottom + 0.01 && w.bbox.bottom() - bottom <= 0.9 * body {
                        bottom = w.bbox.bottom();
                        changed = true;
                    }
                }
            }
        }

        // Gather all available words in this column and vertical band.
        let mut band_words: Vec<u32> = (0..page.words.len() as u32)
            .filter(|&id| {
                if !available[id as usize] {
                    return false;
                }
                let w = &page.words[id as usize];
                !w.rotated
                    && w.bbox.cx() >= col_x0
                    && w.bbox.cx() <= col_x1
                    && w.bbox.cy() >= top - 0.15 * body
                    && w.bbox.cy() <= bottom + 0.15 * body
            })
            .collect();
        if band_words.is_empty() {
            continue;
        }
        let free = |id: &u32| available[*id as usize] && !page.words[*id as usize].rotated;
        limits(page, &mut band_words, free, body);
        band_words.sort_by(|a, b| {
            page.words[*a as usize]
                .bbox
                .x
                .total_cmp(&page.words[*b as usize].bbox.x)
        });

        // Gather math rules belonging to this column and band.
        let band_rules: Vec<MathRule> = math_rules
            .iter()
            .filter(|mr| {
                mr.rect.cx() >= col_x0
                    && mr.rect.cx() <= col_x1
                    && mr.rect.cy() >= top - 0.3 * body
                    && mr.rect.cy() <= bottom + 0.3 * body
            })
            .cloned()
            .collect();

        let rows = split_rows(page, &band_words, &band_rules, body);
        if rows.is_empty() {
            let area = band_words.iter().map(|&id| page.words[id as usize].bbox);
            refused.push(union_all(area));
        }
        let several = rows.len() > 1;
        for (row_words, band_rules) in rows {
            // Separate marginal equation label (right-margin or left-margin) if present.
            let (label, expr_words) =
                extract_marginal_label(page, &row_words, body, Some((col_x0, col_x1)));
            if expr_words.is_empty() || expr_words.len() < 2 && band_rules.is_empty() {
                continue;
            }

            // Distinguish a displayed equation from an inline fraction embedded in prose.
            let prose_count: usize = expr_words
                .iter()
                .map(|&id| prose_words(&spoken(&page.words[id as usize])))
                .sum();
            let currency_count = expr_words
                .iter()
                .filter(|&&id| is_currency(&page.words[id as usize].text))
                .count();
            if currency_count > 0 {
                continue;
            }
            let expr_bbox = union_all(expr_words.iter().map(|&id| page.words[id as usize].bbox));
            let has_label = label.is_some();
            // A line without a bar, a large sign or a number has to look like a formula.
            let anchored = has_label
                || !band_rules.is_empty()
                || expr_words
                    .iter()
                    .any(|&id| towers(&page.words[id as usize], body));
            let ids = expr_words.iter();
            let own: Vec<(u32, &Word)> = ids.map(|&id| (id, &page.words[id as usize])).collect();
            let relation = own.iter().any(|(_, w)| has_math_relation(&w.text));
            if several && !anchored && !(relation && prose_count == 0 && symbolic(ctx, &own)) {
                continue;
            }
            if !has_label
                && (sentence(&own, &band_rules) || prose_count > 0 && runs_on(ctx, &own, body))
            {
                continue;
            }
            let is_display = if has_label {
                prose_count <= 4
            } else {
                // Without an explicit marginal equation tag, require low prose count
                // and avoid full-width prose sentences.
                prose_count <= 2
                    || (prose_count <= 3 && expr_bbox.w < 0.75 * col_w && !band_rules.is_empty())
            };
            if !is_display {
                continue;
            }

            // Ensure no word in expr_words or label is already claimed.
            let mut all_words = expr_words.clone();
            if let Some(ref lbl) = label {
                all_words.extend(lbl.words.iter().copied());
            }
            if all_words.iter().any(|&id| !available[id as usize]) {
                continue;
            }

            // What cannot be put together with certainty stays words.
            let near = |doubt: &Rect| {
                doubt.cx() >= col_x0
                    && doubt.cx() <= col_x1
                    && doubt.cy() >= top - 0.5 * body
                    && doubt.cy() <= bottom + 0.5 * body
            };
            let tree = build_expr(page, &expr_words, &band_rules, body)
                .filter(|_| !rule_doubts.iter().any(near))
                .filter(|_| complete(page, &all_words, &expr_words, &band_rules, body));
            let Some(tree) = tree else {
                // An unread sign may be the relation of the formula.
                let sign = |c: char| relates(c) || c == char::REPLACEMENT_CHARACTER;
                let signs = own
                    .iter()
                    .any(|(_, w)| is_big_op(&w.text).is_some() || w.text.chars().any(sign));
                if anchored && signs {
                    refused.push(expr_bbox);
                }
                continue;
            };
            let latex = long_arrows(expr_to_latex(&tree));

            // Build literal source transcription from the owned words in canonical
            // order so exact character accounting (chars_in == chars_out) holds.
            let mut literal_ids = all_words.clone();
            literal_ids.sort_unstable();
            let literal_text = literal_ids
                .iter()
                .map(|&id| page.words[id as usize].text.as_str())
                .collect::<Vec<_>>()
                .join(" ");

            let mut bbox = expr_bbox;
            for mr in &band_rules {
                bbox = bbox.union(&mr.rect);
            }
            if let Some(ref lbl) = label {
                bbox = bbox.union(&lbl.bbox);
            }

            for &id in &all_words {
                available[id as usize] = false;
                taken[id as usize] = true;
            }

            let mut rule_rects: Vec<Rect> = Vec::new();
            for mr in &band_rules {
                match &mr.kind {
                    RuleKind::Brace { ext_rules, .. } => {
                        rule_rects.extend(ext_rules.iter().copied())
                    }
                    _ => rule_rects.push(mr.rect),
                }
            }
            nodes.push(FormulaNode {
                bbox,
                words: literal_ids,
                literal_text,
                font_size: body,
                formula: Formula {
                    latex,
                    tree,
                    label,
                    display: true,
                    rules: rule_rects,
                },
            });
        }
    }
    // A bracket that a printed formula leaves open is closed in the next one, or a part
    // of the formula is missing.
    nodes.sort_by(|a: &FormulaNode, b| {
        let place = |node: &FormulaNode| (col_for_rect(&node.bbox), node.bbox.y);
        let ((a, y), (b, z)) = (place(a), place(b));
        a.cmp(&b).then(y.total_cmp(&z))
    });
    let open = |node: &FormulaNode| -> i32 {
        let label = node.formula.label.as_ref();
        let own = |id: &&u32| label.is_none_or(|label| !label.words.contains(*id));
        let text = node
            .words
            .iter()
            .filter(own)
            .map(|id| &page.words[*id as usize].text);
        let sign = |c: char| i32::from("([{".contains(c)) - i32::from(")]}".contains(c));
        text.flat_map(|text| text.chars()).map(sign).sum()
    };
    let mut kept: Vec<FormulaNode> = Vec::new();
    let mut rows = nodes.into_iter().peekable();
    while let Some(first) = rows.next() {
        let mut group = vec![first];
        while let Some(next) = rows.next_if(|next| {
            let last = &group[group.len() - 1].bbox;
            let near = next.bbox.y - last.bottom() <= 1.5 * body;
            near && col_for_rect(last) == col_for_rect(&next.bbox)
        }) {
            group.push(next);
        }
        let whole = group.iter().map(&open).sum::<i32>() == 0;
        for node in group {
            if whole || open(&node) == 0 {
                kept.push(node);
                continue;
            }
            for &id in &node.words {
                available[id as usize] = true;
                taken[id as usize] = false;
            }
            refused.push(node.bbox);
        }
    }
    (kept, refused)
}

/// Whether words from left to right are a line of text with a formula in it: it begins
/// and ends with words, or a new sentence begins in it.
fn sentence(words: &[(u32, &Word)], bars: &[MathRule]) -> bool {
    let apart = |w: &&Word| {
        let under = |bar: &MathRule| {
            let near = w.bbox.cy() > bar.band_top - 1.0 && w.bbox.cy() < bar.band_bottom + 1.0;
            near && w.bbox.overlap_x(&bar.rect) > 0.45 * w.bbox.w
        };
        !bars.iter().any(under)
    };
    let line: Vec<&Word> = words.iter().map(|(_, w)| *w).filter(apart).collect();
    let prose = |w: Option<&&Word>| w.is_some_and(|w| is_prose_word(&spoken(w)));
    let begins = |w: &Word| w.text.starts_with(char::is_uppercase) && is_prose_word(&w.text);
    let opens = line.first().is_some_and(|w| {
        w.text.ends_with(',')
            && w.text
                .trim_end_matches(',')
                .chars()
                .all(char::is_alphabetic)
    });
    // Words up to a colon stand before the formula.
    let named = |w: &&Word| w.text.ends_with(':') && is_prose_word(&spoken(w));
    let before = line.iter().position(named);
    let before = before.is_some_and(|end| {
        let plain = |w: &&Word| w.text.chars().any(relates);
        !line[..end].iter().any(plain)
    });
    line.len() > 1 && prose(line.first()) && (opens || prose(line.last()))
        || before
        || line
            .windows(2)
            .any(|pair| pair[0].text.ends_with('.') && begins(pair[1]))
}

/// Whether words from left to right are a line of a paragraph: the line over or under
/// them begins at the same place and is as near as lines of text are.
fn runs_on(ctx: &Ctx, words: &[(u32, &Word)], body: f32) -> bool {
    let Some((_, first)) = words.iter().find(|(_, w)| word_size(w) > 0.88 * body) else {
        return false;
    };
    let begins = |other: &Word| {
        let pitch = (word_baseline(other) - word_baseline(first)).abs();
        !other.rotated
            && !other.hidden
            && (other.bbox.x - first.bbox.x).abs() <= 0.3 * body
            && (0.9 * body..=1.45 * body).contains(&pitch)
            && word_size(other) > 0.88 * body
    };
    // The words of the paragraph go on at the right of the first one.
    let text = |other: &Word| {
        let level = |w: &&Word| {
            (set_baseline(w) - set_baseline(other)).abs() <= 0.1 * body
                && (0.0..=12.0 * body).contains(&(w.bbox.x - other.bbox.x))
        };
        ctx.page
            .words
            .iter()
            .filter(level)
            .filter(|w| is_prose_word(&w.text))
            .count()
            > 1
    };
    ctx.page
        .words
        .iter()
        .any(|other| begins(other) && text(other))
}

/// Whether a sign is higher than the text beside it. The large signs of TeX hang from
/// the line on which they are set.
fn high(bbox: &Rect, baseline: f32, body: f32) -> bool {
    bbox.h >= 1.35 * body || bbox.h >= 0.9 * body && baseline < bbox.cy()
}

/// Whether a delimiter is higher than the text beside it.
fn towers(word: &Word, body: f32) -> bool {
    let clean = clean_symbol(&word.text);
    let mark = clean.chars().all(|c| !c.is_alphanumeric());
    mark && high(&word.bbox, set_baseline(word), body) || is_big_op(&clean).is_some()
}

/// The rows of a display in which several formulas, or the lines of one, stand so close
/// that their fractions touch. Nothing comes back for a matrix or a list of cases.
fn split_rows(
    page: &super::PageInput,
    words: &[u32],
    rules: &[MathRule],
    body: f32,
) -> Vec<(Vec<u32>, Vec<MathRule>)> {
    let word = |id: u32| &page.words[id as usize];
    let pieces = |w: &Word| w.text.chars().any(|c| matches!(c, '⎛'..='⎳'));
    if words.iter().any(|id| pieces(word(*id))) {
        return Vec::new();
    }
    // Each bar with the wider one around it, if there is one.
    let around = |at: usize| {
        let own = &rules[at].rect;
        let outer = |other: &&MathRule| {
            matches!(other.kind, RuleKind::Fraction)
                && other.rect.w > own.w + 0.5
                && own.x >= other.rect.x - 1.0
                && own.right() <= other.rect.right() + 1.0
                && own.cy() >= other.band_top - 0.3 * body
                && own.cy() <= other.band_bottom + 0.3 * body
        };
        rules.iter().any(|other| outer(&other))
    };
    let bars: Vec<&MathRule> = (0..rules.len())
        .filter(|at| matches!(rules[*at].kind, RuleKind::Fraction) && !around(*at))
        .map(|at| &rules[at])
        .collect();
    // The bar that a word stands over or under.
    let bar = |w: &Word| {
        // The height of the letters counts, also for a flat sign.
        let top = w.bbox.y.min(set_baseline(w) - 0.65 * word_size(w));
        let foot = w.bbox.bottom().max(set_baseline(w));
        let away = |bar: &&&MathRule| (top - bar.rect.cy()).max(bar.rect.cy() - foot);
        // The line of text before a fraction can end over its bar.
        let reach = if word_size(w) > 0.88 * body {
            0.75
        } else {
            1.0
        } * body;
        let between = |bar: &MathRule| {
            rules.iter().any(|own| {
                let y = own.rect.cy();
                let inner = (y - bar.rect.cy()) * (y - w.bbox.cy()) < 0.0;
                inner && own.rect.overlap_x(&w.bbox) > 0.0 && own.rect.overlap_x(&bar.rect) > 0.0
            })
        };
        let part = |bar: &&&MathRule| {
            !towers(w, body)
                && (away(bar) <= reach || between(bar))
                && w.bbox.overlap_x(&bar.rect) > 0.45 * w.bbox.w.max(0.1)
                && w.bbox.cy() >= bar.band_top - 0.1 * body
                && w.bbox.cy() <= bar.band_bottom + 0.1 * body
        };
        bars.iter()
            .filter(part)
            .min_by(|a, b| away(a).total_cmp(&away(b)))
    };
    let mut levels: Vec<f32> = bars.iter().map(|bar| bar.rect.cy() + 0.25 * body).collect();
    // The pieces of a brace under or over a term are no text.
    let full = |w: &Word| {
        word_size(w) > 0.88 * body && !towers(w, body) && horiz_brace_tip(&w.text).is_none()
    };
    let free = |id: &&u32| full(word(**id)) && bar(word(**id)).is_none();
    levels.extend(words.iter().filter(free).map(|id| set_baseline(word(*id))));
    levels.sort_by(f32::total_cmp);
    let mut rows: Vec<(f32, f32)> = Vec::new();
    for level in levels {
        match rows.last_mut() {
            Some(row) if level - row.1 <= 0.6 * body => row.1 = level,
            _ => rows.push((level, level)),
        }
    }
    if rows.len() < 2 {
        return vec![(words.to_vec(), rules.to_vec())];
    }
    let axes: Vec<f32> = rows
        .iter()
        .map(|row| 0.5 * (row.0 + row.1) - 0.25 * body)
        .collect();
    let nearest = |y: f32| {
        let far = |at: &usize| (axes[*at] - y).abs();
        (0..axes.len())
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(0)
    };
    let spans = |w: &Word| {
        let inside = |axis: &&f32| w.bbox.y < **axis && w.bbox.bottom() > **axis;
        axes.iter().filter(inside).count() > 1
    };
    if words.iter().any(|id| spans(word(*id))) {
        return Vec::new();
    }
    // Limits belong to the row of their operator.
    let signs: Vec<&Word> = words
        .iter()
        .map(|id| word(*id))
        .filter(|w| is_big_op(&w.text).is_some())
        .collect();
    let limit = |w: &Word| {
        let away = |sign: &&&Word| {
            let gap = limit_gap(&w.bbox, sign, body)?;
            (!full(w) && !towers(w, body)).then_some((gap, sign.bbox.cy()))
        };
        let near = signs.iter().filter_map(|sign| away(&sign));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, y)| y)
    };
    let mut parts = vec![(Vec::new(), Vec::new()); rows.len()];
    for id in words {
        let w = word(*id);
        let level = match bar(w) {
            Some(bar) => bar.rect.cy(),
            None if full(w) => set_baseline(w) - 0.25 * body,
            None => limit(w).unwrap_or(w.bbox.cy()),
        };
        parts[nearest(level)].0.push(*id);
    }
    for rule in rules {
        let holds = |bar: &&&MathRule| {
            rule.rect.x >= bar.rect.x - 1.0
                && rule.rect.right() <= bar.rect.right() + 1.0
                && rule.rect.cy() >= bar.band_top - 0.3 * body
                && rule.rect.cy() <= bar.band_bottom + 0.3 * body
        };
        let level = match &rule.kind {
            RuleKind::Radical(sign) => word(*sign).bbox.cy(),
            _ => rule.rect.cy(),
        };
        let level = bars.iter().find(holds).map_or(level, |bar| bar.rect.cy());
        parts[nearest(level)].1.push(rule.clone());
    }
    parts.retain(|part| !part.0.is_empty());
    parts
}

/// How far a small word stands over or under a large sign, where it can be a limit of
/// it. An integral has its limits at its right side.
fn limit_gap(own: &Rect, sign: &Word, body: f32) -> Option<f32> {
    let integral = is_big_op(&sign.text).is_some_and(|name| name.ends_with("int"));
    let sign = &sign.bbox;
    let beside = match integral {
        true => (-0.55 * body..=0.65 * body).contains(&(own.x - sign.right())),
        false => (own.cx() - sign.cx()).abs() <= 0.5 * sign.w + 0.65 * body,
    };
    let gap = (own.y - sign.bottom()).max(sign.y - own.bottom());
    let outer = (own.cy() - sign.cy()).abs() >= if integral { 0.15 } else { 0.4 } * sign.h;
    (beside && outer && gap <= 0.95 * body).then_some(gap)
}

/// Adds to the words of a display the small ones over and under its large signs.
fn limits(page: &super::PageInput, words: &mut Vec<u32>, free: impl Fn(&u32) -> bool, body: f32) {
    let word = |id: u32| &page.words[id as usize];
    let small = |id: &u32| word_size(word(*id)) <= 0.88 * body && !towers(word(*id), body);
    let mut more: Vec<u32> = (0..page.words.len() as u32)
        .filter(|id| free(id) && small(id) && !words.contains(id))
        .collect();
    let signs: Vec<&Word> = words
        .iter()
        .map(|id| word(*id))
        .filter(|w| is_big_op(&w.text).is_some())
        .collect();
    let mut found: Vec<u32> = Vec::new();
    loop {
        let at = more.iter().position(|id| {
            let own = word(*id);
            let limit = |sign: &&Word| {
                limit_gap(&own.bbox, sign, body).is_some_and(|gap| gap <= 0.6 * body)
            };
            let beside = |other: &u32| {
                let other = word(*other);
                let gap = (own.bbox.x - other.bbox.right()).max(other.bbox.x - own.bbox.right());
                (set_baseline(own) - set_baseline(other)).abs() <= 0.25 * body && gap <= 0.45 * body
            };
            signs.iter().any(limit) || found.iter().any(beside)
        });
        let Some(at) = at else {
            break;
        };
        found.push(more.swap_remove(at));
    }
    words.extend(found);
    words.sort_by(|a, b| word(*a).bbox.x.total_cmp(&word(*b).bbox.x));
}

/// Whether everything that is printed in the area of a formula has a place in it. A
/// bar over a letter, a wide accent, a word of another row or a second line of limits
/// would be lost, and a formula without them says something else.
fn complete(
    page: &super::PageInput,
    all: &[u32],
    words: &[u32],
    rules: &[MathRule],
    body: f32,
) -> bool {
    let word = |id: u32| &page.words[id as usize];
    let mut area = union_all(words.iter().map(|id| word(*id).bbox));
    for rule in rules {
        area = area.union(&rule.rect);
    }
    let within = |r: &Rect| {
        r.cx() > area.x && r.cx() < area.right() && r.cy() > area.y && r.cy() < area.bottom()
    };
    let limits: Vec<&Word> = words
        .iter()
        .map(|id| word(*id))
        .filter(|w| word_size(w) <= 0.88 * body && !towers(w, body))
        .collect();
    // A mark over or under a large sign that is not known to have limits.
    let signs = words.iter().map(|id| word(*id));
    let grown: Vec<&Word> = signs
        .filter(|w| word_size(w) > 0.88 * body && w.text.chars().count() == 1)
        .filter(|w| towers(w, body) && is_big_op(&w.text).is_none())
        .filter(|w| !w.text.contains(|c: char| "√()[]{}|‖/\\⌊⌋⌈⌉⟨⟩".contains(c)))
        .filter(|w| !w.text.contains(|c: char| matches!(c, '⎛'..='⎳' | '⏐')))
        .collect();
    let lost = |id: u32| {
        let own = word(id);
        let limit = |sign: &&Word| {
            let near = limit_gap(&own.bbox, sign, body).is_some_and(|gap| gap <= 0.6 * body);
            near && word_size(own) <= 0.88 * body && !towers(own, body)
        };
        let second = |limit: &&Word| {
            let gap = (own.bbox.y - limit.bbox.bottom()).max(limit.bbox.y - own.bbox.bottom());
            word_size(own) <= 0.88 * body
                && (word_size(own) - word_size(limit)).abs() <= 0.1 * body
                && own.bbox.overlap_x(&limit.bbox) > 0.0
                && gap <= 0.35 * body
        };
        // The brackets of a matrix reach into each of its rows.
        let reaches = towers(own, body)
            && own.bbox.cx() > area.x
            && own.bbox.cx() < area.right()
            && own.bbox.overlap_y(&area) > 0.4 * area.h;
        let part =
            within(&own.bbox) || reaches || limits.iter().any(second) || grown.iter().any(limit);
        !own.hidden && !all.contains(&id) && part
    };
    // Brackets that a program has drawn as shapes.
    let reach = area.grow(0.3 * body);
    let drawn = |r: &Rect| r.intersection_area(&reach) > 0.5 * r.area().max(1.0);
    // The letters of a line stand one behind the other.
    let tangled = |a: &Word, b: &Word| {
        let level = (set_baseline(a) - set_baseline(b)).abs() <= 0.1 * body;
        level && a.bbox.overlap_x(&b.bbox) > 0.4 * body
    };
    let tangled = words.iter().enumerate().any(|(at, a)| {
        let mut rest = words[at + 1..].iter();
        rest.any(|b| tangled(word(*a), word(*b)))
    });
    // A fraction without a relation is a formula only where nothing stands beside it.
    let relation = words.iter().any(|id| word(*id).text.chars().any(relates));
    let beside = |id: u32| {
        let own = &word(id).bbox;
        let gap = (area.x - own.right()).max(own.x - area.right());
        !word(id).hidden
            && !all.contains(&id)
            && gap <= 3.0 * body
            && area.overlap_y(own) > 0.5 * own.h
    };
    // A row that ends in a sign goes on elsewhere.
    let last = words.iter().map(|id| word(*id));
    let last = last.max_by(|a, b| a.bbox.right().total_cmp(&b.bbox.right()));
    let open = last.is_some_and(|w| {
        let marked = w
            .scripts
            .last()
            .is_some_and(|run| run.end as usize == w.text.len());
        !marked && word_size(w) > 0.88 * body && w.text.ends_with(relates)
    });
    let count = page.words.len() as u32;
    // Without a letter of the size of the text it is the exponent of something.
    let loose = words.iter().all(|id| word_size(word(*id)) <= 0.76 * body);
    // A fraction bar that is typed as a row of dashes.
    let typed = |w: &Word| {
        let dash = |c: char| matches!(c, '-' | '_' | '=' | '\u{2010}'..='\u{2015}' | '−' | '─');
        let text: Vec<char> = w.text.chars().collect();
        text.windows(3).any(|run| run.iter().all(|c| dash(*c)))
    };
    if open
        || loose
        || words.iter().any(|id| typed(word(*id)))
        || tangled
        || page.drawings.iter().any(drawn)
        || (0..count).any(lost)
        || (!relation && (0..count).any(beside))
    {
        return false;
    }
    let known = |rule: &Rect| {
        rules.iter().any(|own| match &own.kind {
            // The lines between the pieces of a narrow brace are short.
            RuleKind::Brace { .. } => {
                let brace = own.rect.grow(1.0);
                rule.x >= brace.x
                    && rule.right() <= brace.right()
                    && (brace.y..=brace.bottom()).contains(&rule.cy())
            }
            _ => {
                let level = (own.rect.cy() - rule.cy()).abs() <= 1.0;
                level && own.rect.overlap_x(rule) > 0.5 * rule.w
            }
        })
    };
    let thin = |rule: &&Rect| rule.h <= 2.5 && rule.w >= 1.0;
    let bars = page.rules.iter().chain(&page.images).chain(&page.fills);
    let above = |rule: &Rect| {
        let over = |id: &u32| {
            let own = &word(*id).bbox;
            let gap = own.y - rule.bottom();
            own.overlap_x(rule) > 0.5 * rule.w && (-0.5 * body..=0.25 * body).contains(&gap)
        };
        // The bar of a fraction of which only one half is here.
        let gap = (area.y - rule.bottom()).max(rule.y - area.bottom());
        let half = area.overlap_x(rule) > 0.5 * area.w.max(rule.w) && gap <= 0.6 * body;
        half || words.iter().any(over)
    };
    let mut bars = bars.filter(thin).filter(|rule| within(rule) || above(rule));
    bars.all(known) && words.iter().all(|id| plain(&word(*id).text))
}

/// Whether the characters of a word are those of formulas and of the text in them. A
/// letter of another kind that stands alone comes from a font whose signs have the codes
/// of letters.
fn plain(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let sign = |c: char| {
        matches!(u32::from(c),
            0x370..=0x3ff | 0x2010..=0x2016 | 0x2020..=0x2022 | 0x2026 | 0x2030..=0x2037
            | 0x2070..=0x209f | 0x20d0..=0x20ff | 0x2100..=0x23ff | 0x2500..=0x27ff
            | 0x2900..=0x2bff | 0x1d400..=0x1d7ff)
            || "¬±·×÷°µ′¹²³¼½¾§¶ıȷ\u{fffd}".contains(c)
            || ACCENTS.iter().any(|(mark, _)| *mark == c)
            || matches!(c, '\u{fe00}'..='\u{fe0f}' | '\u{2061}'..='\u{2064}')
    };
    let own = |c: char| match c {
        c if accented(c).is_some() => true,
        '`' | '^' | '~' | '"' => false,
        c if c.is_ascii() => true,
        // The letters of words, but not one alone.
        c if c.is_alphabetic() && !sign(c) => letters > 2,
        '\'' | '’' => true,
        c => sign(c),
    };
    text.chars().all(own)
}

/// Separate a marginal equation number like `(7)` or `(4.1)` at the far right
/// or far left of a displayed formula band.
fn extract_marginal_label(
    page: &super::PageInput,
    sorted_words: &[u32],
    body: f32,
    edges: Option<(f32, f32)>,
) -> (Option<EquationLabel>, Vec<u32>) {
    if sorted_words.len() < 2 {
        return (None, sorted_words.to_vec());
    }
    // The numbers of the formulas of a page stand one under the other.
    let column = |own: u32, edge: fn(&Rect) -> f32| {
        let place = edge(&page.words[own as usize].bbox);
        let other = |(id, w): (usize, &Word)| {
            id != own as usize
                && (edge(&w.bbox) - place).abs() <= 0.1 * body
                && parse_equation_label(&w.text).is_some()
        };
        page.words.iter().enumerate().any(other)
    };
    // Try right-margin label (most common: reqno).
    let last_id = *sorted_words.last().unwrap();
    let last = &page.words[last_id as usize];
    if let Some(key) = parse_equation_label(&last.text) {
        let rest_right = sorted_words[..sorted_words.len() - 1]
            .iter()
            .map(|&id| page.words[id as usize].bbox.right())
            .fold(f32::MIN, f32::max);
        let gap = last.bbox.x - rest_right;
        let flush = edges.is_some_and(|(_, edge)| (last.bbox.right() - edge).abs() <= 0.5 * body)
            || column(last_id, |r| r.right());
        if gap >= 2.0 * body || (flush && gap >= 0.9 * body) {
            let label = EquationLabel {
                text: last.text.clone(),
                key,
                bbox: last.bbox,
                words: vec![last_id],
            };
            return (Some(label), sorted_words[..sorted_words.len() - 1].to_vec());
        }
    }
    // Try left-margin label (leqno).
    let first_id = sorted_words[0];
    let first = &page.words[first_id as usize];
    if let Some(key) = parse_equation_label(&first.text) {
        let rest_left = sorted_words[1..]
            .iter()
            .map(|&id| page.words[id as usize].bbox.x)
            .fold(f32::MAX, f32::min);
        let gap = rest_left - first.bbox.right();
        let flush = edges.is_some_and(|(edge, _)| (first.bbox.x - edge).abs() <= 0.5 * body)
            || column(first_id, |r| r.x);
        if gap >= 2.0 * body || (flush && gap >= 0.9 * body) {
            let label = EquationLabel {
                text: first.text.clone(),
                key,
                bbox: first.bbox,
                words: vec![first_id],
            };
            return (Some(label), sorted_words[1..].to_vec());
        }
    }
    // Also handle labels of several words like "(", "7", ")" or "Eq.", "3" at the right margin.
    for parts in [3, 2] {
        if sorted_words.len() <= parts {
            continue;
        }
        let tail = &sorted_words[sorted_words.len() - parts..];
        let texts: Vec<&str> = tail
            .iter()
            .map(|&id| page.words[id as usize].text.as_str())
            .collect();
        let joined = texts.concat();
        if let Some(key) = parse_equation_label(&joined).or_else(|| named_label(&joined)) {
            let tight = tail.windows(2).all(|p| {
                let a = &page.words[p[0] as usize];
                let b = &page.words[p[1] as usize];
                (b.bbox.x - a.bbox.right()).abs() <= 0.5 * body
                    && (set_baseline(a) - set_baseline(b)).abs() <= 0.25 * body
            });
            let head = &sorted_words[..sorted_words.len() - parts];
            let rest_right = head
                .iter()
                .map(|&id| page.words[id as usize].bbox.right())
                .fold(f32::MIN, f32::max);
            let tail_left = page.words[tail[0] as usize].bbox.x;
            if tight && tail_left - rest_right >= 2.0 * body {
                let bbox = union_all(tail.iter().map(|&id| page.words[id as usize].bbox));
                let label = EquationLabel {
                    text: texts.join(" "),
                    key,
                    bbox,
                    words: tail.to_vec(),
                };
                return (Some(label), head.to_vec());
            }
        }
    }
    (None, sorted_words.to_vec())
}

#[derive(Clone)]
struct Item {
    expr: Expr,
    bbox: Rect,
    baseline: f32,
    size: f32,
    /// Set for tall delimiters/operators so fences and scripts align cleanly.
    delimiter: Option<char>,
    big_op: Option<&'static str>,
    word_id: Option<u32>,
}

fn open_to_close(c: char) -> Option<char> {
    match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '⟨' => Some('⟩'),
        '⌊' => Some('⌋'),
        '⌈' => Some('⌉'),
        '|' => Some('|'),
        '‖' => Some('‖'),
        _ => None,
    }
}

fn word_to_expr(word_id: u32, word: &Word) -> Expr {
    if word.scripts.is_empty() {
        return Expr::Atom {
            text: word.text.clone(),
            word: word_id,
            bbox: word.bbox,
        };
    }
    // Split intra-word scripts (e.g. `ax−2`, `dy2`, `H2SO4`, `Sn`, `2,`).
    let text = word.text.as_str();
    let end = text.len();
    let mut valid = true;
    let mut cursor = 0usize;
    let mut parts: Vec<(&str, Option<ScriptRun>)> = Vec::new();
    for run in &word.scripts {
        let (s, e) = (run.start as usize, run.end as usize);
        if s < cursor || e > end || s >= e || !text.is_char_boundary(s) || !text.is_char_boundary(e)
        {
            valid = false;
            break;
        }
        if s > cursor {
            parts.push((&text[cursor..s], None));
        }
        parts.push((&text[s..e], Some(*run)));
        cursor = e;
    }
    if !valid || parts.is_empty() {
        return Expr::Atom {
            text: word.text.clone(),
            word: word_id,
            bbox: word.bbox,
        };
    }
    if cursor < end {
        parts.push((&text[cursor..end], None));
    }
    // If the word STARTS with a script run (like `2,` in `y 2,`), emit the first
    // script as a plain atom so spatial script attachment can attach it to `y`,
    // keeping any trailing punctuation separate.
    let mut seq: Vec<Expr> = Vec::new();
    for (piece, script) in parts {
        let atom = Expr::Atom {
            text: piece.to_owned(),
            word: word_id,
            bbox: word.bbox,
        };
        match script {
            None => seq.push(atom),
            Some(run) => {
                let lowered = run.lowered;
                if let Some(prev) = seq.pop() {
                    let node = match prev {
                        Expr::Script {
                            base,
                            sup,
                            sub,
                            bbox,
                        } => {
                            let own = Expr::Script {
                                base,
                                bbox,
                                sup,
                                sub,
                            };
                            join_script(own, atom, !lowered, run.inner, run.behind)
                        }
                        other => Expr::Script {
                            bbox: word.bbox,
                            base: Box::new(other),
                            sup: (!lowered).then(|| Box::new(atom.clone())),
                            sub: lowered.then(|| Box::new(atom)),
                        },
                    };
                    seq.push(node);
                } else {
                    seq.push(atom);
                }
            }
        }
    }
    if seq.len() == 1 {
        seq.pop().unwrap()
    } else {
        Expr::Seq {
            items: seq,
            bbox: word.bbox,
        }
    }
}

fn make_item(word_id: u32, word: &Word) -> Item {
    let clean = clean_symbol(&word.text);
    let delimiter = {
        let mut chars = clean.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None)
                if matches!(
                    c,
                    '(' | ')'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '⟨'
                        | '⟩'
                        | '⌊'
                        | '⌋'
                        | '⌈'
                        | '⌉'
                        | '|'
                        | '‖'
                ) =>
            {
                Some(c)
            }
            _ => None,
        }
    };
    let big_op = is_big_op(&clean);
    let expr = word_to_expr(word_id, word);
    Item {
        expr,
        bbox: word.bbox,
        baseline: set_baseline(word),
        size: word_size(word),
        delimiter,
        big_op,
        word_id: Some(word_id),
    }
}

fn build_expr(
    page: &super::PageInput,
    expr_words: &[u32],
    band_rules: &[MathRule],
    body: f32,
) -> Option<Expr> {
    let level = &Cell::new(true);
    let mut items: Vec<Item> = Vec::with_capacity(expr_words.len());
    for &id in expr_words {
        let w = &page.words[id as usize];
        if w.text.contains(char::REPLACEMENT_CHARACTER) {
            level.set(false);
        }
        let end = band_rules.iter().find_map(|rule| {
            let RuleKind::Radical(sign) = rule.kind else {
                return None;
            };
            let (line, sign) = (&rule.rect, &page.words[sign as usize].bbox);
            let under = w.bbox.cy() > line.cy() && w.bbox.cy() <= sign.bottom() + 0.5 * body;
            (under && w.bbox.x < line.right() && w.bbox.x >= line.x - 0.4 * body)
                .then_some(line.right())
        });
        if let Some((root, rest)) = end.and_then(|end| cut(w, end, body)) {
            items.extend(marks_first(id, &root));
            items.push(make_item(id, &rest));
            continue;
        }
        items.extend(brackets(id, w, body).unwrap_or_else(|| marks_first(id, w)));
    }
    let mut items = strokes(items, body);

    // Sort rules so inner fractions and radicals reduce first (ascending width),
    // and enclosing horizontal braces (\underbrace/\overbrace) reduce afterward
    // so `\underbrace{\frac{x+1}{y}}_{\text{ratio}}` wraps the reduced fraction.
    let mut rules: Vec<MathRule> = band_rules.to_vec();
    rules.sort_by(|a, b| {
        let a_brace = matches!(a.kind, RuleKind::Brace { .. });
        let b_brace = matches!(b.kind, RuleKind::Brace { .. });
        a_brace.cmp(&b_brace).then(a.rect.w.total_cmp(&b.rect.w))
    });
    let mut used_rules = vec![false; rules.len()];

    // Pass 1: Reduce horizontal rules bottom-up (smallest width first).
    for (r_idx, mr) in rules.iter().enumerate() {
        if used_rules[r_idx] {
            continue;
        }
        match &mr.kind {
            RuleKind::Radical(sign_id) => {
                let sign_id = *sign_id;
                let Some(sign_pos) = items.iter().position(|it| it.word_id == Some(sign_id)) else {
                    continue;
                };
                let sign_bbox = items[sign_pos].bbox;
                let slack = (0.4 * body).min(0.45 * mr.rect.w + 1.5);
                // Optional small degree index perched above-left of the radical hook.
                let index_pos = items.iter().enumerate().position(|(i, it)| {
                    i != sign_pos
                        && it.size <= 0.85 * body
                        && it.bbox.right() <= sign_bbox.cx() + 0.4 * body
                        && it.bbox.x >= sign_bbox.x - 0.85 * body
                        && it.bbox.bottom() <= sign_bbox.cy() + 0.35 * body
                        && it.bbox.y >= sign_bbox.y - 0.55 * body
                });
                let body_indices: Vec<usize> = items
                    .iter()
                    .enumerate()
                    .filter(|&(i, it)| {
                        let protruding_close = matches!(it.delimiter, Some(')' | ']' | '}'))
                            && it.bbox.cx() > mr.rect.right() + 0.05 * body;
                        i != sign_pos
                            && Some(i) != index_pos
                            && !protruding_close
                            && it.bbox.cy() > mr.rect.cy()
                            && it.bbox.cy() <= sign_bbox.bottom() + 0.5 * body
                            && it.bbox.cx() >= mr.rect.x - slack
                            && it.bbox.cx() <= mr.rect.right() + slack
                    })
                    .map(|(i, _)| i)
                    .collect();
                if body_indices.is_empty() {
                    continue;
                }
                let mut remove_set: HashSet<usize> = body_indices.iter().copied().collect();
                remove_set.insert(sign_pos);
                if let Some(idx) = index_pos {
                    remove_set.insert(idx);
                }
                let body_items: Vec<Item> =
                    body_indices.iter().map(|&i| items[i].clone()).collect();
                let index_expr = index_pos.map(|i| Box::new(items[i].expr.clone()));
                let mut body_expr = reduce_flat_items(body_items, body, level);
                let mut trailing_punct: Option<Expr> = None;
                if let Expr::Seq {
                    items: ref mut seq, ..
                } = body_expr
                    && seq.len() >= 2
                    && let Some(Expr::Atom { text, bbox, .. }) = seq.last()
                    && text.chars().all(|c| ",.;:".contains(c))
                    && bbox.right() > mr.rect.right() + 0.05 * body
                {
                    trailing_punct = seq.pop();
                    if seq.len() == 1 {
                        body_expr = seq.pop().unwrap();
                    }
                }
                let mut combined = sign_bbox.union(&mr.rect).union(&body_expr.bbox());
                if let Some(ref idx) = index_expr {
                    combined = combined.union(&idx.bbox());
                }
                let base_y = body_expr.bbox().bottom();
                let mut kept = Vec::with_capacity(items.len() - remove_set.len() + 2);
                for (i, it) in items.into_iter().enumerate() {
                    if !remove_set.contains(&i) {
                        kept.push(it);
                    }
                }
                kept.push(Item {
                    expr: Expr::Sqrt {
                        index: index_expr,
                        body: Box::new(body_expr),
                        sign_word: Some(sign_id),
                        rule: Some(mr.rect),
                        bbox: combined,
                    },
                    bbox: combined,
                    baseline: base_y,
                    size: body,
                    delimiter: None,
                    big_op: None,
                    word_id: None,
                });
                if let Some(punct) = trailing_punct {
                    let mut p_bbox = punct.bbox();
                    p_bbox.x = combined.right() + 0.1;
                    kept.push(Item {
                        expr: punct,
                        bbox: p_bbox,
                        baseline: base_y,
                        size: body,
                        delimiter: None,
                        big_op: None,
                        word_id: None,
                    });
                }
                items = kept;
                used_rules[r_idx] = true;
            }
            RuleKind::Fraction => {
                let rule = mr.rect;
                let slack = (0.4 * body).min(0.45 * rule.w + 1.5);
                // Vertical bounds stop at any wider enclosing rule directly above or below.
                let top_wall = rules
                    .iter()
                    .enumerate()
                    .filter(|&(j, other)| {
                        j != r_idx
                            && !used_rules[j]
                            && other.rect.cy() < rule.cy() - 0.5
                            && other.rect.overlap_x(&rule) > 0.5 * rule.w
                    })
                    .map(|(_, other)| other.rect.cy())
                    .fold(f32::NEG_INFINITY, f32::max);
                let bottom_wall = rules
                    .iter()
                    .enumerate()
                    .filter(|&(j, other)| {
                        j != r_idx
                            && !used_rules[j]
                            && other.rect.cy() > rule.cy() + 0.5
                            && other.rect.overlap_x(&rule) > 0.5 * rule.w
                    })
                    .map(|(_, other)| other.rect.cy())
                    .fold(f32::INFINITY, f32::min);

                let mut above_idx = Vec::new();
                let mut below_idx = Vec::new();
                for (i, it) in items.iter().enumerate() {
                    // Skip tall delimiters spanning across the fraction bar (they enclose it!)
                    // and horizontal brace corner pieces belonging to an enclosing brace.
                    if it.delimiter.is_some()
                        && it.bbox.y < rule.cy() - 0.2 * body
                        && it.bbox.bottom() > rule.cy() + 0.2 * body
                    {
                        continue;
                    }
                    if let Expr::Atom { ref text, .. } = it.expr
                        && horiz_brace_tip(text).is_some()
                    {
                        continue;
                    }
                    // Detect edge-straddling ambiguity for doubt reporting.
                    let ov = it.bbox.overlap_x(&rule);
                    let ratio = ov / it.bbox.w.max(0.1);
                    let in_x = it.bbox.cx() >= rule.x - slack
                        && it.bbox.cx() <= rule.right() + slack
                        && ratio >= 0.45;
                    let vertically_near = (it.bbox.cy() < rule.cy()
                        && it.bbox.cy() > top_wall
                        && rule.cy() - it.bbox.bottom() <= 1.8 * body)
                        || (it.bbox.cy() > rule.cy()
                            && it.bbox.cy() < bottom_wall
                            && it.bbox.y - rule.cy() <= 1.8 * body);
                    if vertically_near && !in_x && (0.15..0.45).contains(&ratio) {
                        level.set(false);
                    }
                    if !in_x {
                        continue;
                    }
                    // Only a part of this word stands over or under the bar.
                    if it.bbox.x < rule.x - 0.3 * body
                        || it.bbox.right() > rule.right() + 0.3 * body
                    {
                        level.set(false);
                    }
                    if it.bbox.cy() < rule.cy()
                        && it.bbox.cy() > top_wall
                        && rule.cy() - it.bbox.bottom() <= 2.4 * body
                    {
                        above_idx.push(i);
                    } else if it.bbox.cy() > rule.cy()
                        && it.bbox.cy() < bottom_wall
                        && it.bbox.y - rule.cy() <= 2.4 * body
                    {
                        below_idx.push(i);
                    }
                }
                if above_idx.is_empty() || below_idx.is_empty() {
                    level.set(false);
                    continue;
                }
                let remove_set: HashSet<usize> =
                    above_idx.iter().chain(&below_idx).copied().collect();
                let above_items: Vec<Item> = above_idx.iter().map(|&i| items[i].clone()).collect();
                let below_items: Vec<Item> = below_idx.iter().map(|&i| items[i].clone()).collect();
                let num_expr = reduce_flat_items(above_items, body, level);
                let den_expr = reduce_flat_items(below_items, body, level);
                let combined = rule.union(&num_expr.bbox()).union(&den_expr.bbox());
                let mut kept = Vec::with_capacity(items.len() - remove_set.len() + 1);
                for (i, it) in items.into_iter().enumerate() {
                    if !remove_set.contains(&i) {
                        kept.push(it);
                    }
                }
                kept.push(Item {
                    expr: Expr::Frac {
                        num: Box::new(num_expr),
                        den: Box::new(den_expr),
                        rule,
                        bbox: combined,
                    },
                    bbox: combined,
                    // TeX math axis sits ~0.25 em above the baseline.
                    baseline: rule.cy() + 0.25 * body,
                    size: body,
                    delimiter: None,
                    big_op: None,
                    word_id: None,
                });
                items = kept;
                used_rules[r_idx] = true;
            }
            RuleKind::Brace {
                under,
                piece_words,
                ext_rules,
            } => {
                let under = *under;
                let piece_set: HashSet<u32> = piece_words.iter().copied().collect();
                let brect = mr.rect;
                let slack = 0.45 * body;
                let mut piece_idx = Vec::new();
                let mut body_idx = Vec::new();
                let mut note_idx = Vec::new();
                for (i, it) in items.iter().enumerate() {
                    if it.word_id.is_some_and(|wid| piece_set.contains(&wid)) {
                        piece_idx.push(i);
                        continue;
                    }
                    // Skip tall delimiters spanning past the brace horizontally/vertically.
                    if it.delimiter.is_some()
                        && (it.bbox.cx() < brect.x - 0.1 * body
                            || it.bbox.cx() > brect.right() + 0.1 * body)
                    {
                        continue;
                    }
                    let ov = it.bbox.overlap_x(&brect);
                    if ov <= 0.45 * it.bbox.w.max(0.1)
                        || it.bbox.cx() < brect.x - slack
                        || it.bbox.cx() > brect.right() + slack
                    {
                        continue;
                    }
                    if under {
                        if it.bbox.cy() < brect.cy() && brect.y - it.bbox.bottom() <= 1.55 * body {
                            body_idx.push(i);
                        } else if it.bbox.cy() > brect.cy()
                            && it.bbox.y - brect.bottom() <= 1.2 * body
                        {
                            note_idx.push(i);
                        }
                    } else if it.bbox.cy() > brect.cy() && it.bbox.y - brect.bottom() <= 1.55 * body
                    {
                        body_idx.push(i);
                    } else if it.bbox.cy() < brect.cy() && brect.y - it.bbox.bottom() <= 1.2 * body
                    {
                        note_idx.push(i);
                    }
                }
                // A centered brace annotation like `k copies` under `a + b` can be slightly
                // wider than the brace itself; pull in adjacent script-sized words sitting
                // on the exact same note baseline without grabbing main-line operators.
                if !note_idx.is_empty() {
                    let mut note_left = note_idx
                        .iter()
                        .map(|&i| items[i].bbox.x)
                        .fold(brect.x, f32::min);
                    let mut note_right = note_idx
                        .iter()
                        .map(|&i| items[i].bbox.right())
                        .fold(brect.right(), f32::max);
                    let note_cy = note_idx.iter().map(|&i| items[i].bbox.cy()).sum::<f32>()
                        / note_idx.len() as f32;
                    let mut expanded = true;
                    while expanded {
                        expanded = false;
                        for (i, it) in items.iter().enumerate() {
                            if piece_idx.contains(&i)
                                || body_idx.contains(&i)
                                || note_idx.contains(&i)
                                || it.delimiter.is_some()
                                || it.size > 0.85 * body
                            {
                                continue;
                            }
                            let same_side = if under {
                                it.bbox.cy() > brect.cy()
                                    && it.bbox.y - brect.bottom() <= 1.2 * body
                            } else {
                                it.bbox.cy() < brect.cy()
                                    && brect.y - it.bbox.bottom() <= 1.2 * body
                            };
                            if !same_side || (it.bbox.cy() - note_cy).abs() > 0.35 * body {
                                continue;
                            }
                            let near_edge = (note_left - it.bbox.right() <= 0.65 * body
                                && it.bbox.x < note_left)
                                || (it.bbox.x - note_right <= 0.65 * body
                                    && it.bbox.right() > note_right);
                            if near_edge {
                                note_idx.push(i);
                                note_left = note_left.min(it.bbox.x);
                                note_right = note_right.max(it.bbox.right());
                                expanded = true;
                            }
                        }
                    }
                }
                if body_idx.is_empty() {
                    level.set(false);
                    continue;
                }
                let remove_set: HashSet<usize> = piece_idx
                    .iter()
                    .chain(&body_idx)
                    .chain(&note_idx)
                    .copied()
                    .collect();
                let body_items: Vec<Item> = body_idx.iter().map(|&i| items[i].clone()).collect();
                let body_base = body_items
                    .iter()
                    .map(|it| it.baseline)
                    .fold(brect.cy(), f32::max);
                let body_expr = reduce_flat_items(body_items, body, level);
                let note_expr = if note_idx.is_empty() {
                    None
                } else {
                    let note_items: Vec<Item> =
                        note_idx.iter().map(|&i| items[i].clone()).collect();
                    Some(Box::new(reduce_flat_items(note_items, body * 0.75, level)))
                };
                let mut combined = brect.union(&body_expr.bbox());
                if let Some(ref n) = note_expr {
                    combined = combined.union(&n.bbox());
                }
                let mut kept = Vec::with_capacity(items.len() - remove_set.len() + 1);
                for (i, it) in items.into_iter().enumerate() {
                    if !remove_set.contains(&i) {
                        kept.push(it);
                    }
                }
                kept.push(Item {
                    expr: Expr::Brace {
                        under,
                        body: Box::new(body_expr),
                        note: note_expr,
                        piece_words: piece_words.to_vec(),
                        rules: ext_rules.clone(),
                        bbox: combined,
                    },
                    bbox: combined,
                    baseline: body_base,
                    size: body,
                    delimiter: None,
                    big_op: None,
                    word_id: None,
                });
                items = kept;
                used_rules[r_idx] = true;
            }
        }
    }

    let expr = reduce_flat_items(items, body, level);
    level.get().then_some(expr)
}

/// The two parts of a word that goes on behind the place `end`, where the line of its
/// root ends. The places of its characters come from their usual widths.
fn cut(word: &Word, end: f32, body: f32) -> Option<(Word, Word)> {
    let slack = if word.text.ends_with([',', '.', ';', ')']) {
        0.08
    } else {
        0.2
    };
    if word.bbox.right() <= end + slack * body {
        return None;
    }
    let raised = |at: usize| {
        let holds = |run: &&ScriptRun| (run.start as usize..run.end as usize).contains(&at);
        word.scripts.iter().any(|run| holds(&run))
    };
    let width = |at: usize, c: char| match c {
        _ if raised(at) => 0.7,
        '(' | ')' | '[' | ']' | ',' | '.' | '|' | ';' => 0.6,
        _ => 1.0,
    };
    let all: f32 = word.text.char_indices().map(|(at, c)| width(at, c)).sum();
    let unit = word.bbox.w / all.max(0.1);
    let mut x = word.bbox.x;
    let mut best: Option<(usize, f32)> = None;
    for (at, c) in word.text.char_indices() {
        if at > 0 && !raised(at) && best.is_none_or(|(_, own)| (own - end).abs() > (x - end).abs())
        {
            best = Some((at, x));
        }
        x += width(at, c) * unit;
    }
    let (at, x) = best.filter(|(_, x)| (x - end).abs() <= 0.35 * body)?;
    let (mut root, mut rest) = (word.clone(), word.clone());
    root.text = word.text[..at].to_owned();
    root.scripts.retain(|run| (run.end as usize) <= at);
    root.bbox = Rect::from_edges(word.bbox.x, word.bbox.y, x, word.bbox.bottom());
    rest.text = word.text[at..].to_owned();
    rest.scripts.retain(|run| run.start as usize >= at);
    for run in &mut rest.scripts {
        run.start -= at as u32;
        run.end -= at as u32;
    }
    // It must not count as a part under the line.
    let left = x.max(end + 0.45 * body);
    let right = word.bbox.right().max(left + 0.1);
    rest.bbox = Rect::from_edges(left, word.bbox.y, right, word.bbox.bottom());
    Some((root, rest))
}

/// A word, without the raised or lowered characters at its start. Those belong to the
/// word before it.
fn marks_first(id: u32, word: &Word) -> Vec<Item> {
    let mut end = 0;
    let lead = word.scripts.iter().take_while(|run| {
        let next = run.start as usize == end;
        end = if next { run.end as usize } else { end };
        next
    });
    let lead: Vec<ScriptRun> = lead.cloned().collect();
    let Some(rest) = word
        .text
        .get(end..)
        .filter(|rest| end > 0 && !rest.is_empty())
    else {
        return vec![make_item(id, word)];
    };
    let small = 0.7 * word.text[..end].chars().count() as f32;
    let unit = word.bbox.w / (small + rest.chars().count() as f32);
    let size = word_size(word);
    let mut left = word.bbox.x;
    let mut items = Vec::new();
    for run in &lead {
        let Some(text) = word.text.get(run.start as usize..run.end as usize) else {
            return vec![make_item(id, word)];
        };
        let mut part = word.clone();
        part.text = text.to_owned();
        part.scripts.clear();
        part.bbox.x = left;
        part.bbox.w = 0.7 * unit * text.chars().count() as f32;
        part.bbox.h = 0.55 * word.bbox.h;
        if run.lowered {
            part.bbox.y = word.bbox.bottom() - part.bbox.h;
        }
        left = part.bbox.right();
        // Over or under the one before it.
        if !items.is_empty() && run.inner.is_none() && !run.behind {
            part.bbox.x -= 0.1 * size;
        }
        let mut item = make_item(id, &part);
        let shift = |lowered: bool| if lowered { 0.18 } else { -0.38 };
        let deeper = run.inner.map_or(0.0, |raised| 0.7 * shift(!raised));
        item.baseline = set_baseline(word) + (shift(run.lowered) + deeper) * size;
        item.size = if run.inner.is_some() { 0.5 } else { 0.7 } * size;
        items.push(item);
    }
    let mut part = word.clone();
    part.text = rest.to_owned();
    part.scripts = word.scripts[lead.len()..].to_vec();
    for run in &mut part.scripts {
        run.start -= end as u32;
        run.end -= end as u32;
    }
    part.bbox = Rect::from_edges(left, word.bbox.y, word.bbox.right(), word.bbox.bottom());
    items.push(make_item(id, &part));
    items
}

/// The items with the pieces of each long vertical stroke as one sign.
fn strokes(items: Vec<Item>, body: f32) -> Vec<Item> {
    let mut whole: Vec<Item> = Vec::with_capacity(items.len());
    for item in items {
        let stroke = |it: &Item| it.delimiter.filter(|c| matches!(c, '|' | '‖'));
        let joins = |it: &&mut Item| {
            stroke(&item).is_some()
                && stroke(it) == stroke(&item)
                && (it.bbox.x - item.bbox.x).abs() <= 0.05 * body
                && it.bbox.y <= item.bbox.bottom() + 0.35 * body
                && item.bbox.y <= it.bbox.bottom() + 0.35 * body
        };
        let Some(first) = whole.iter_mut().find(joins) else {
            whole.push(item);
            continue;
        };
        let bbox = first.bbox.union(&item.bbox);
        let mut items = match std::mem::replace(&mut first.expr, item.expr) {
            Expr::Seq { items, .. } => items,
            one => vec![one],
        };
        items.push(first.expr.clone());
        first.expr = Expr::Seq { items, bbox };
        first.bbox = bbox;
        first.baseline = bbox.cy() + 0.25 * body;
        first.word_id = None;
    }
    whole
}

/// Whether these are the pieces of one long stroke.
fn stroke(items: &[Expr]) -> bool {
    let piece = |item: &Expr| match item {
        Expr::Atom { text, .. } => matches!(text.as_str(), "|" | "‖"),
        _ => false,
    };
    items.len() > 1 && items.iter().all(piece)
}

/// Whether an item is a sign without letters that is higher than the text.
fn tower(item: &Item) -> bool {
    fn bare(expr: &Expr) -> bool {
        match expr {
            Expr::Atom { text, .. } => !text.chars().any(char::is_alphanumeric),
            Expr::Seq { items, .. } => items.iter().all(bare),
            _ => false,
        }
    }
    high(&item.bbox, item.baseline, item.size) && bare(&item.expr)
}

/// The single brackets of a word that is nothing but high brackets, such as the end of
/// two groups.
fn brackets(id: u32, word: &Word, body: f32) -> Option<Vec<Item>> {
    let clean = clean_symbol(&word.text);
    let count = clean.chars().count();
    let sign = |c: char| "()[]{}⟨⟩⌊⌋⌈⌉".contains(c);
    let tall = high(&word.bbox, set_baseline(word), body);
    if count < 2 || !tall || !clean.chars().all(sign) {
        return None;
    }
    let wide = word.bbox.w / count as f32;
    let one = |(at, sign): (usize, char)| {
        let mut part = word.clone();
        part.text = sign.to_string();
        part.scripts.clear();
        part.bbox.x += at as f32 * wide;
        part.bbox.w = wide;
        make_item(id, &part)
    };
    Some(clean.chars().enumerate().map(one).collect())
}

/// Reduce a group of items with no remaining unconsumed rules:
/// big operators + limits, tall fences, spatial scripts, and left-to-right sequence.
///
/// `level` becomes false when full-size parts of one row are at different heights. Then
/// the order from left to right is not the order of the formula.
fn reduce_flat_items(mut items: Vec<Item>, body: f32, level: &Cell<bool>) -> Expr {
    if items.is_empty() {
        return Expr::Seq {
            items: Vec::new(),
            bbox: Rect::default(),
        };
    }

    // Pass A: Big operators (\sum, \prod, \int, \lim) with stacked or side limits.
    while let Some(op_idx) = items.iter().position(|it| it.big_op.is_some()) {
        let op_cmd = items[op_idx].big_op.unwrap();
        let op_bbox = items[op_idx].bbox;
        let op_word = items[op_idx].word_id;
        let is_integral = matches!(op_cmd, "\\int" | "\\iint" | "\\iiint" | "\\oint");

        let mut upper_idx = Vec::new();
        let mut lower_idx = Vec::new();
        for (i, it) in items.iter().enumerate() {
            if i == op_idx || it.big_op.is_some() || it.delimiter.is_some() {
                continue;
            }
            let small = it.size <= 0.88 * body;
            if !small {
                continue;
            }
            if !is_integral {
                // Display stacked limits: horizontally overlapping op, directly above or below.
                let h_aligned = it.bbox.cx() >= op_bbox.x - 0.65 * body
                    && it.bbox.cx() <= op_bbox.right() + 0.65 * body;
                if h_aligned
                    && it.bbox.cy() < op_bbox.y + 0.25 * body
                    && op_bbox.y - it.bbox.bottom() <= 0.95 * body
                {
                    upper_idx.push(i);
                } else if h_aligned
                    && it.bbox.cy() > op_bbox.bottom() - 0.25 * body
                    && it.bbox.y - op_bbox.bottom() <= 0.95 * body
                {
                    lower_idx.push(i);
                }
            } else {
                // Integral limits sit to the top-right and bottom-right of the integral sign.
                let gap = it.bbox.x - op_bbox.right();
                let near_right = (-0.55 * body..=0.65 * body).contains(&gap);
                if near_right {
                    if it.bbox.cy() <= op_bbox.y + 0.35 * op_bbox.h {
                        upper_idx.push(i);
                    } else if it.bbox.cy() >= op_bbox.bottom() - 0.35 * op_bbox.h {
                        lower_idx.push(i);
                    }
                }
            }
        }
        // The limits of a sign are set over and under its middle.
        let others: Vec<Rect> = items
            .iter()
            .enumerate()
            .filter(|(at, it)| *at != op_idx && it.big_op.is_some())
            .map(|(_, it)| it.bbox)
            .collect();
        let foreign = |it: &Item| {
            let off = |sign: &Rect| (it.bbox.cx() - sign.cx()).abs();
            !is_integral && others.iter().any(|sign| off(sign) < off(&op_bbox))
        };
        upper_idx.retain(|at| !foreign(&items[*at]));
        lower_idx.retain(|at| !foreign(&items[*at]));
        // Absorb horizontally contiguous tokens on the same limit baseline (e.g. `i`, `=`, `1`).
        let grow_limit = |seed: &mut Vec<usize>, items: &[Item]| {
            loop {
                let mut added = false;
                for (i, it) in items.iter().enumerate() {
                    let own = i == op_idx || seed.contains(&i);
                    if own || it.size > 0.88 * body || foreign(it) {
                        continue;
                    }
                    let touches = seed.iter().any(|&s| {
                        let other = &items[s];
                        (it.baseline - other.baseline).abs() <= 0.25 * body
                            && (it.bbox.x - other.bbox.right()).max(other.bbox.x - it.bbox.right())
                                <= 0.45 * body
                    });
                    if touches {
                        seed.push(i);
                        added = true;
                    }
                }
                if !added {
                    break;
                }
            }
        };
        grow_limit(&mut upper_idx, &items);
        grow_limit(&mut lower_idx, &items);

        // The two words of "arg min" have one limit.
        let arg = |it: &&Item| {
            let word = matches!(&it.expr, Expr::Atom { text, .. } if text == "arg");
            word && (-0.1 * body..=0.5 * body).contains(&(op_bbox.x - it.bbox.right()))
        };
        let seat = items.iter().find(arg);
        let seat = seat.map_or(op_bbox, |it| it.bbox.union(&op_bbox));
        for limit in [&upper_idx, &lower_idx] {
            let whole = union_all(limit.iter().map(|at| items[*at].bbox));
            let off = (whole.cx() - seat.cx()).abs();
            if !limit.is_empty() && !is_integral && off > 0.4 * body {
                level.set(false);
            }
        }
        let mut remove: HashSet<usize> = upper_idx.iter().chain(&lower_idx).copied().collect();
        remove.insert(op_idx);
        let upper_expr = (!upper_idx.is_empty()).then(|| {
            let mut sub: Vec<Item> = upper_idx.iter().map(|&i| items[i].clone()).collect();
            sub.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
            Box::new(reduce_flat_items(sub, body, level))
        });
        let lower_expr = (!lower_idx.is_empty()).then(|| {
            let mut sub: Vec<Item> = lower_idx.iter().map(|&i| items[i].clone()).collect();
            sub.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
            Box::new(reduce_flat_items(sub, body, level))
        });
        let mut bbox = op_bbox;
        if let Some(ref u) = upper_expr {
            bbox = bbox.union(&u.bbox());
        }
        if let Some(ref l) = lower_expr {
            bbox = bbox.union(&l.bbox());
        }
        let mut kept = Vec::with_capacity(items.len() - remove.len() + 1);
        for (i, it) in items.into_iter().enumerate() {
            if !remove.contains(&i) {
                kept.push(it);
            }
        }
        kept.push(Item {
            expr: Expr::BigOp {
                op: op_cmd.to_owned(),
                word: op_word,
                lower: lower_expr,
                upper: upper_expr,
                bbox,
            },
            bbox,
            baseline: op_bbox.cy() + 0.25 * body,
            size: body,
            delimiter: None,
            big_op: None,
            word_id: None,
        });
        items = kept;
    }

    // Pass B: Enclosing tall fences (\left( ... \right), \left[ ... \right], etc.).
    items.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    loop {
        // The innermost pair first.
        let mut matched: Option<(usize, usize)> = None;
        let mut open: Vec<usize> = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let tall = high(&item.bbox, item.baseline, body);
            let Some(sign) = item.delimiter.filter(|_| tall) else {
                continue;
            };
            let pair = |&from: &usize| {
                let other = &items[from];
                let level = item.bbox.overlap_y(&other.bbox);
                other.delimiter.and_then(open_to_close) == Some(sign)
                    && level >= 0.6 * item.bbox.h.min(other.bbox.h)
            };
            if let Some(from) = open.iter().rposition(pair) {
                matched = Some((open[from], at));
                break;
            }
            if open_to_close(sign).is_some() {
                open.push(at);
            }
        }
        let Some((open_i, close_i)) = matched else {
            break;
        };
        let open_item = items[open_i].clone();
        let close_item = items[close_i].clone();
        let open_c = open_item.delimiter.unwrap();
        let close_c = close_item.delimiter.unwrap();
        let fence_top = open_item.bbox.y.min(close_item.bbox.y);
        let fence_bottom = open_item.bbox.bottom().max(close_item.bbox.bottom());
        let inside_idx: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|&(k, it)| {
                k != open_i
                    && k != close_i
                    && it.bbox.cx() > open_item.bbox.cx()
                    && it.bbox.cx() < close_item.bbox.cx()
                    && it.bbox.cy() >= fence_top - 0.2 * body
                    && it.bbox.cy() <= fence_bottom + 0.2 * body
            })
            .map(|(k, _)| k)
            .collect();
        if inside_idx.is_empty() {
            items[open_i].delimiter = None;
            items[close_i].delimiter = None;
            continue;
        }
        let mut remove: HashSet<usize> = inside_idx.iter().copied().collect();
        remove.insert(open_i);
        remove.insert(close_i);
        let inside_items: Vec<Item> = inside_idx.iter().map(|&k| items[k].clone()).collect();
        let body_expr = reduce_flat_items(inside_items, body, level);
        let bbox = open_item
            .bbox
            .union(&close_item.bbox)
            .union(&body_expr.bbox());
        let mut kept = Vec::with_capacity(items.len() - remove.len() + 1);
        for (k, it) in items.into_iter().enumerate() {
            if !remove.contains(&k) {
                kept.push(it);
            }
        }
        kept.push(Item {
            expr: Expr::Fenced {
                open: open_c.to_string(),
                close: close_c.to_string(),
                open_word: open_item.word_id,
                close_word: close_item.word_id,
                body: Box::new(body_expr),
                bbox,
            },
            bbox,
            baseline: bbox.cy() + 0.25 * body,
            size: body,
            delimiter: None,
            big_op: None,
            word_id: None,
        });
        kept.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
        items = kept;
    }

    // Pass C: Spatial superscripts and subscripts attached to preceding base item.
    items.sort_by(|a, b| {
        a.bbox
            .x
            .total_cmp(&b.bbox.x)
            .then(a.bbox.y.total_cmp(&b.bbox.y))
    });
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    let mut idx = 0;
    while idx < items.len() {
        let cur = items[idx].clone();
        // Check whether `cur` is a raised/lowered script of the immediately preceding item.
        if let Some(prev) = out.last_mut() {
            let gap = cur.bbox.x - prev.bbox.right();
            let tall_prev =
                matches!(prev.expr, Expr::Fenced { .. } | Expr::Frac { .. }) || tower(prev);
            // The bar of a fraction on the line stands at the height of a minus sign.
            let aloft = matches!(cur.expr, Expr::Frac { .. })
                && !tall_prev
                && prev.baseline - cur.baseline >= 0.2 * body;
            let small = cur.size <= 0.86 * prev.size.max(body * 0.8) || aloft;
            // A lowered mark can stand under a raised one, and the other way round.
            let rise = prev.baseline - cur.baseline;
            let last = match &prev.expr {
                Expr::Seq { items, .. } => items.last(),
                other => Some(other),
            };
            let (free, taken) = match last {
                Some(Expr::Script { sup, sub, .. }) if rise > 0.0 => (sup.is_none(), sup.is_some()),
                Some(Expr::Script { sub, .. }) => (sub.is_none(), sub.is_some()),
                _ => (false, false),
            };
            let start = match last {
                Some(Expr::Script { base, .. }) => cur.bbox.x - base.bbox().right(),
                _ => f32::MIN,
            };
            let under = free && (gap >= -cur.bbox.w - 0.35 * body || start >= -0.25 * body);
            let beside = (-0.25 * body..=0.55 * body).contains(&gap) || (under && gap < 0.0);
            let is_script = small && beside && {
                if tall_prev {
                    cur.bbox.cy() < prev.bbox.y + 0.35 * prev.bbox.h
                        || cur.bbox.cy() > prev.bbox.bottom() - 0.35 * prev.bbox.h
                } else {
                    let rise = (prev.baseline - cur.baseline) / prev.size.max(1.0);
                    (0.18..=0.95).contains(&rise) || (-0.65..=-0.08).contains(&rise)
                }
            };
            if is_script {
                let raised = if tall_prev {
                    cur.bbox.cy() < prev.bbox.cy()
                } else {
                    prev.baseline - cur.baseline > 0.0
                };
                // Gather horizontally contiguous tokens belonging to the same script
                // group (including nested scripts such as `2^{n}` in `x^{2^{n}}` or
                // `a_i` in `x^{a_i}`) while staying on the same side of `prev`'s
                // baseline, then recursively reduce them at the script's type size.
                let mut script_items = vec![cur.clone()];
                let mut next = idx + 1;
                while next < items.len() {
                    let cand = &items[next];
                    let last_s = script_items.last().unwrap();
                    let s_gap = cand.bbox.x - last_s.bbox.right();
                    let same_side = if tall_prev {
                        if raised {
                            cand.bbox.cy() < prev.bbox.cy()
                        } else {
                            cand.bbox.cy() > prev.bbox.cy()
                        }
                    } else if raised {
                        prev.baseline - cand.baseline >= 0.16 * prev.size.max(1.0)
                    } else {
                        cand.baseline - prev.baseline >= 0.08 * prev.size.max(1.0)
                    };
                    if cand.size <= 0.86 * prev.size.max(body * 0.8)
                        && same_side
                        && (-0.2 * body..=0.45 * body).contains(&s_gap)
                    {
                        script_items.push(cand.clone());
                        next += 1;
                    } else {
                        break;
                    }
                }
                // What stands under the next sign belongs to that sign.
                let part = union_all(script_items.iter().map(|it| it.bbox));
                if let Some(sign) = items.get(next).filter(|it| it.size > 0.88 * body) {
                    let width = part.w.min(sign.bbox.w).max(0.1);
                    if part.overlap_x(&sign.bbox) > 0.5 * width {
                        level.set(false);
                    }
                }
                let script_expr = if script_items.len() == 1 {
                    script_items.pop().unwrap().expr
                } else {
                    reduce_flat_items(script_items, cur.size.max(body * 0.5), level)
                };
                let new_bbox = prev.bbox.union(&script_expr.bbox());
                let prev_expr = std::mem::replace(
                    &mut prev.expr,
                    Expr::Seq {
                        items: Vec::new(),
                        bbox: Rect::default(),
                    },
                );
                // A mark of a mark is smaller than a mark of the letter: TeX sets it at 5
                // points beside 9, the editors of Word set the first mark at 7 beside 12.
                let level = if raised { -0.38 } else { 0.18 };
                let nested = (taken && !tall_prev && cur.size < 0.57 * prev.size)
                    .then_some(cur.baseline < prev.baseline + level * prev.size);
                let behind = free && gap >= -0.06 * body;
                prev.expr = join_script(prev_expr, script_expr, raised, nested, behind);
                prev.bbox = new_bbox;
                idx = next;
                continue;
            }
        }
        out.push(cur);
        idx += 1;
    }

    if !even(&out) {
        level.set(false);
    }
    if out.len() == 1 {
        out.pop().unwrap().expr
    } else {
        let bbox = union_all(out.iter().map(|it| it.bbox));
        Expr::Seq {
            items: out.into_iter().map(|it| it.expr).collect(),
            bbox,
        }
    }
}

/// Whether the full-size words of a row stand on one line.
fn even(row: &[Item]) -> bool {
    let written = |it: &&Item| {
        let plain = matches!(
            it.expr,
            Expr::Atom { .. } | Expr::Script { .. } | Expr::Seq { .. }
        );
        // High brackets hang below the line on which they are set.
        plain && it.delimiter.is_none() && !tower(it)
    };
    let size = row
        .iter()
        .filter(written)
        .map(|it| it.size)
        .fold(0.0, f32::max);
    let full = row
        .iter()
        .filter(written)
        .filter(|it| it.size > 0.88 * size);
    let heights: Vec<f32> = full.map(|it| it.baseline).collect();
    // A small part beside the line that no letter took has an unknown meaning.
    let line = heights.first().copied().unwrap_or(0.0);
    // A mark of a mark can stand at the height of the line.
    let loose = |it: &&Item| {
        let off = (it.baseline - line).abs() > 0.12 * size;
        it.size <= 0.86 * size && off || it.size <= 0.76 * size
    };
    if !heights.is_empty() && row.iter().filter(written).any(|it| loose(&it)) {
        return false;
    }
    let low = heights.iter().copied().fold(f32::MAX, f32::min);
    let high = heights.iter().copied().fold(f32::MIN, f32::max);
    heights.is_empty() || high - low <= 0.35 * size
}

/// An expression with a raised or lowered part at its last letter. Where that letter
/// has one on this side, the part continues it or, with `nested`, is raised or lowered
/// at its end. An index that stands behind one on the other side stays there.
fn join_script(expr: Expr, part: Expr, raised: bool, nested: Option<bool>, behind: bool) -> Expr {
    let own = expr.bbox();
    let whole = own.union(&part.bbox());
    match expr {
        Expr::Seq { mut items, .. } if !items.is_empty() && !stroke(&items) => {
            let last = items
                .pop()
                .map(|last| join_script(last, part, raised, nested, behind));
            items.extend(last);
            Expr::Seq { items, bbox: whole }
        }
        Expr::Script {
            base,
            mut sup,
            mut sub,
            ..
        } => {
            let other = if raised { &sub } else { &sup };
            let free = if raised { &sup } else { &sub }.is_none();
            let sign = |c: char| is_big_op(c.encode_utf8(&mut [0; 4])).is_some();
            let letter = !matches!(base.as_ref(), Expr::Atom { text, .. } if text.ends_with(sign));
            let indices = other.as_ref().is_some_and(|other| {
                let all = |digits: bool| [index(other, digits), index(&part, digits)];
                all(!raised) == [true; 2] && all(false) != [false; 2]
            });
            if behind && free && letter && indices {
                let bbox = own;
                let base = Box::new(Expr::Script {
                    base,
                    sup,
                    sub,
                    bbox,
                });
                let part = Some(Box::new(part));
                let (sup, sub) = if raised { (part, None) } else { (None, part) };
                return Expr::Script {
                    base,
                    sup,
                    sub,
                    bbox: whole,
                };
            }
            let side = if raised { &mut sup } else { &mut sub };
            let joined = match (side.take(), nested) {
                (None, _) => part,
                (Some(own), Some(up)) => join_script(*own, part, up, None, false),
                (Some(own), None) => {
                    let bbox = own.bbox().union(&part.bbox());
                    let mut items = match *own {
                        Expr::Seq { items, .. } => items,
                        one => vec![one],
                    };
                    items.push(part);
                    Expr::Seq { items, bbox }
                }
            };
            *side = Some(Box::new(joined));
            Expr::Script {
                base,
                sup,
                sub,
                bbox: whole,
            }
        }
        base => {
            let part = Some(Box::new(part));
            let (sup, sub) = if raised { (part, None) } else { (None, part) };
            Expr::Script {
                base: Box::new(base),
                sup,
                sub,
                bbox: whole,
            }
        }
    }
}

/// Whether a raised or lowered part consists of the indices of a tensor. A power, a
/// charge or a prime does not tell its place, and digits only do so with `digits`.
fn index(part: &Expr, digits: bool) -> bool {
    match part {
        Expr::Atom { text, .. } => text.chars().all(|c| {
            c.is_alphabetic() || matches!(c, ',' | ';' | ' ') || digits && c.is_ascii_digit()
        }),
        Expr::Seq { items, .. } => items.iter().all(|item| index(item, digits)),
        Expr::Script { base, .. } => index(base, digits),
        _ => false,
    }
}

const SYMBOLS: &[(char, &str)] = &[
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
    ('◦', "circ"),
    ('≤', "leq"),
    ('≥', "geq"),
    ('≠', "neq"),
    ('≈', "approx"),
    ('≡', "equiv"),
    ('∼', "sim"),
    ('≃', "simeq"),
    ('≅', "cong"),
    ('∝', "propto"),
    ('∈', "in"),
    ('∉', "notin"),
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
    ('∑', "sum"),
    ('∏', "prod"),
    ('∫', "int"),
    ('∮', "oint"),
    ('√', "sqrt"),
    ('⟨', "langle"),
    ('⟩', "rangle"),
    ('⌊', "lfloor"),
    ('⌋', "rfloor"),
    ('⌈', "lceil"),
    ('⌉', "rceil"),
    ('\u{b5}', "mu"),
    ('\u{2206}', "Delta"),
    ('\u{2126}', "Omega"),
    ('ϱ', "varrho"),
    ('ϖ', "varpi"),
    ('ϰ', "varkappa"),
    ('⊤', "top"),
    ('⊥', "perp"),
    ('⟂', "perp"),
    ('ℓ', "ell"),
    ('ℏ', "hbar"),
    ('ℵ', "aleph"),
    ('ℜ', "Re"),
    ('ℑ', "Im"),
    ('℘', "wp"),
    ('∠', "angle"),
    ('⋆', "star"),
    ('†', "dagger"),
    ('‡', "ddagger"),
    ('∵', "because"),
    ('∴', "therefore"),
    ('∙', "bullet"),
    ('⋄', "diamond"),
    ('⊙', "odot"),
    ('⊖', "ominus"),
    ('⊘', "oslash"),
    ('⊎', "uplus"),
    ('⊔', "sqcup"),
    ('⊓', "sqcap"),
    ('⊞', "boxplus"),
    ('⊠', "boxtimes"),
    ('∖', "setminus"),
    ('≪', "ll"),
    ('≫', "gg"),
    ('≍', "asymp"),
    ('≐', "doteq"),
    ('≜', "triangleq"),
    ('≲', "lesssim"),
    ('≳', "gtrsim"),
    ('⩽', "leqslant"),
    ('⩾', "geqslant"),
    ('≺', "prec"),
    ('≻', "succ"),
    ('≼', "preccurlyeq"),
    ('≽', "succcurlyeq"),
    ('⪯', "preceq"),
    ('⪰', "succeq"),
    ('⊊', "subsetneq"),
    ('⊋', "supsetneq"),
    ('⊈', "nsubseteq"),
    ('⊑', "sqsubseteq"),
    ('⊒', "sqsupseteq"),
    ('∋', "ni"),
    ('∄', "nexists"),
    ('∤', "nmid"),
    ('∣', "mid"),
    ('∦', "nparallel"),
    ('⊢', "vdash"),
    ('⊣', "dashv"),
    ('⊨', "models"),
    ('⋈', "bowtie"),
    ('□', "square"),
    ('■', "blacksquare"),
    ('△', "triangle"),
    ('▽', "triangledown"),
    ('▲', "blacktriangle"),
    ('↑', "uparrow"),
    ('↓', "downarrow"),
    ('↕', "updownarrow"),
    ('⇑', "Uparrow"),
    ('⇓', "Downarrow"),
    ('↗', "nearrow"),
    ('↘', "searrow"),
    ('↖', "nwarrow"),
    ('↙', "swarrow"),
    ('↪', "hookrightarrow"),
    ('↩', "hookleftarrow"),
    ('↠', "twoheadrightarrow"),
    ('⇀', "rightharpoonup"),
    ('⇁', "rightharpoondown"),
    ('⇌', "rightleftharpoons"),
    ('⇄', "rightleftarrows"),
    ('⇝', "rightsquigarrow"),
    ('⟶', "longrightarrow"),
    ('⟵', "longleftarrow"),
    ('⟷', "longleftrightarrow"),
    ('⟹', "Longrightarrow"),
    ('⟸', "Longleftarrow"),
    ('⟺', "Longleftrightarrow"),
    ('⟼', "longmapsto"),
    ('⋮', "vdots"),
    ('⋱', "ddots"),
    ('⋃', "bigcup"),
    ('⋂', "bigcap"),
    ('⋁', "bigvee"),
    ('⋀', "bigwedge"),
    ('⨆', "bigsqcup"),
    ('⨄', "biguplus"),
    ('⨀', "bigodot"),
    ('⨁', "bigoplus"),
    ('⨂', "bigotimes"),
    ('∐', "coprod"),
    ('∬', "iint"),
    ('∭', "iiint"),
];

/// The marks that stand over a letter.
const ACCENTS: [(char, &str); 10] = [
    ('\u{300}', "grave"),
    ('\u{301}', "acute"),
    ('\u{302}', "hat"),
    ('\u{303}', "tilde"),
    ('\u{304}', "bar"),
    ('\u{306}', "breve"),
    ('\u{307}', "dot"),
    ('\u{308}', "ddot"),
    ('\u{30c}', "check"),
    ('\u{20d7}', "vec"),
];

/// Letters with a mark over them, each behind its letter.
const MARKED: [(char, &str); 9] = [
    ('\u{300}', "aàeèiìnǹoòuùwẁyỳAÀEÈIÌNǸOÒUÙWẀYỲ"),
    (
        '\u{301}',
        "aácćeégǵiíkḱlĺmḿnńoópṕrŕsśuúwẃyýzźAÁCĆEÉGǴIÍKḰLĹMḾNŃOÓPṔRŔSŚUÚWẂYÝZŹ",
    ),
    (
        '\u{302}',
        "aâcĉeêgĝhĥiîjĵoôsŝuûwŵyŷzẑAÂCĈEÊGĜHĤIÎJĴOÔSŜUÛWŴYŶZẐ",
    ),
    ('\u{303}', "aãeẽiĩnñoõuũvṽyỹAÃEẼIĨNÑOÕUŨVṼYỸ"),
    ('\u{304}', "aāeēgḡiīoōuūyȳAĀEĒGḠIĪOŌUŪYȲ"),
    ('\u{306}', "aăeĕgğiĭoŏuŭAĂEĔGĞIĬOŎUŬ"),
    (
        '\u{307}',
        "aȧbḃcċdḋeėfḟgġhḣmṁnṅoȯpṗrṙsṡtṫwẇxẋyẏzżAȦBḂCĊDḊEĖFḞGĠHḢIİMṀNṄOȮPṖRṘSṠTṪWẆXẊYẎZŻ",
    ),
    ('\u{308}', "aäeëhḧiïoötẗuüwẅxẍyÿAÄEËHḦIÏOÖUÜWẄXẌYŸ"),
    (
        '\u{30c}',
        "aǎcčdďeěgǧhȟiǐjǰkǩlľnňoǒrřsštťuǔzžAǍCČDĎEĚGǦHȞIǏKǨLĽNŇOǑRŘSŠTŤUǓZŽ",
    ),
];

/// Functions with a command of their own.
const FUNCTIONS: [&str; 23] = [
    "sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "exp", "log", "ln", "lim",
    "sup", "inf", "max", "min", "det", "dim", "ker", "arg", "deg", "gcd",
];

/// The letter and the mark of an accented letter.
fn accented(c: char) -> Option<(char, char)> {
    MARKED.iter().find_map(|(mark, letters)| {
        let letters: Vec<char> = letters.chars().collect();
        let pair = letters.chunks(2).find(|pair| pair[1] == c)?;
        Some((pair[0], *mark))
    })
}

/// The plain letter of a letter from one of the alphabets of mathematics, and the
/// commands that set it in that alphabet, the outer one first. Letters are italic in a
/// formula without one.
fn alphabet(c: char) -> Option<(char, &'static [&'static str])> {
    const KINDS: [&[&str]; 13] = [
        &["mathbf"],
        &[],
        &["boldsymbol"],
        &["mathcal"],
        &["boldsymbol", "mathcal"],
        &["mathfrak"],
        &["mathbb"],
        &["boldsymbol", "mathfrak"],
        &["mathsf"],
        &["boldsymbol", "mathsf"],
        &["mathsf"],
        &["boldsymbol", "mathsf"],
        &["mathtt"],
    ];
    const GREEK: &str = "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΘΣΤΥΦΧΨΩ∇αβγδεζηθικλμνξοπρςστυφχψω∂ϵϑϰϕϱϖ";
    let letter = |at: u32| match at {
        0..=25 => char::from_u32(0x41 + at),
        _ => char::from_u32(0x61 + at - 26),
    };
    // Those that Unicode had before the others.
    let known = "ℎℬℰℱℋℐℒℳℛℯℊℴℭℌℜℨℂℍℕℙℚℝℤ".chars().position(|own| own == c);
    if let Some(at) = known {
        let plain = "hBEFHILMRegoCHRZCHNPQRZ".chars().nth(at)?;
        let kind = [1, 3, 5, 6][usize::from(at > 0) + usize::from(at > 11) + usize::from(at > 15)];
        return Some((plain, KINDS[kind]));
    }
    let code = u32::from(c);
    match code {
        0x1d400..=0x1d6a3 => {
            let at = code - 0x1d400;
            Some((letter(at % 52)?, KINDS[(at / 52) as usize]))
        }
        0x1d6a8..=0x1d7cb => {
            let at = code - 0x1d6a8;
            let kind = [0, 1, 2, 9, 11][(at / 58) as usize];
            // The letters of \\mathbf have no Greek ones.
            let commands = if kind == 0 { KINDS[2] } else { KINDS[kind] };
            Some((GREEK.chars().nth((at % 58) as usize)?, commands))
        }
        0x1d7ce..=0x1d7ff => {
            let at = code - 0x1d7ce;
            let kind = [0, 6, 8, 9, 12][(at / 10) as usize];
            Some((char::from_u32(0x30 + at % 10)?, KINDS[kind]))
        }
        _ => None,
    }
}

fn encode_atom(text: &str) -> String {
    let mut clean = clean_symbol(text);
    if clean.chars().any(|c| accented(c).is_some()) && !is_prose_word(&clean) {
        let parts = clean
            .chars()
            .map(|c| accented(c).map_or((c, None), |(c, mark)| (c, Some(mark))));
        clean = parts
            .flat_map(|(c, mark)| [Some(c), mark])
            .flatten()
            .collect();
    }
    if FUNCTIONS.contains(&clean.as_str()) {
        return format!("\\{clean}");
    }
    let mut out = String::new();
    let mut done = 0;
    let chars: Vec<char> = clean.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if ACCENTS.iter().any(|(mark, _)| *mark == c) || i < done {
            continue;
        }
        // A function with its bracket in one word, like cos(v).
        if c.is_ascii_lowercase() && (i == 0 || !chars[i - 1].is_alphabetic()) {
            let run = chars[i..].iter().take_while(|c| c.is_ascii_alphabetic());
            let run: String = run.collect();
            if FUNCTIONS.contains(&run.as_str()) {
                out.push('\\');
                out.push_str(&run);
                done = i + run.len();
                if chars.get(done).is_some_and(|c| c.is_alphabetic()) {
                    out.push(' ');
                }
                continue;
            }
        }
        let accent = chars
            .get(i + 1)
            .and_then(|next| ACCENTS.iter().find(|(mark, _)| mark == next));
        if let Some((_, accent)) = accent {
            out.push_str(&format!("\\{accent}{{{}}}", encode_atom(&c.to_string())));
            continue;
        }
        if let Some((letter, commands)) = alphabet(c) {
            let own = encode_atom(&letter.to_string());
            let own = commands
                .iter()
                .rev()
                .fold(own, |own, command| format!("\\{command}{{{own}}}"));
            out.push_str(&own);
            let next = chars
                .get(i + 1)
                .map(|next| alphabet(*next).map_or(*next, |own| own.0));
            if own.starts_with('\\')
                && !own.ends_with('}')
                && next.is_some_and(|n| n.is_ascii_alphabetic())
            {
                out.push(' ');
            }
            continue;
        }
        if let Some((_, name)) = SYMBOLS.iter().find(|(s, _)| *s == c) {
            out.push('\\');
            out.push_str(name);
            let next = chars
                .get(i + 1)
                .map(|next| alphabet(*next).map_or(*next, |own| own.0));
            if next.is_some_and(|n| n.is_ascii_alphabetic()) {
                out.push(' ');
            }
            continue;
        }
        match c {
            '‖' | '∥' => out.push_str("\\|"),
            '−' | '–' => out.push('-'),
            '′' => out.push('\''),
            '{' | '}' | '#' | '%' | '&' | '$' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '\\' => out.push_str("\\backslash "),
            other => out.push(other),
        }
    }
    out
}

fn fence_cmd(s: &str) -> String {
    match s {
        "{" => "\\{".to_owned(),
        "}" => "\\}".to_owned(),
        "⟨" => "\\langle".to_owned(),
        "⟩" => "\\rangle".to_owned(),
        "⌊" => "\\lfloor".to_owned(),
        "⌋" => "\\rfloor".to_owned(),
        "⌈" => "\\lceil".to_owned(),
        "⌉" => "\\rceil".to_owned(),
        "‖" => "\\|".to_owned(),
        other => other.to_owned(),
    }
}

/// TeX draws a long arrow as a minus or an equals sign with an arrow at its end.
fn long_arrows(latex: String) -> String {
    let mut out = latex;
    for (parts, name) in [
        (["-", "\\rightarrow"], "\\longrightarrow"),
        (["=", "\\Rightarrow"], "\\Longrightarrow"),
        (["\\leftarrow", "-"], "\\longleftarrow"),
        (["\\Leftarrow", "="], "\\Longleftarrow"),
        (["\\leftarrow", "\\rightarrow"], "\\longleftrightarrow"),
        (["\\Leftarrow", "\\Rightarrow"], "\\Longleftrightarrow"),
    ] {
        for between in ["", " "] {
            out = out.replace(&parts.join(between), name);
        }
    }
    out
}

/// A part of a formula that is a word of a language, such as "for" or "if", and stands
/// apart from its neighbours.
fn speech(items: &[Expr], at: usize) -> Option<&str> {
    let Expr::Atom { text, bbox, .. } = &items[at] else {
        return None;
    };
    let short = ["if", "or", "in", "is", "of", "on", "as", "by", "at", "to"];
    // A letter is half as wide as the type is high, and a blank a quarter or more.
    let letters: Vec<char> = text.chars().collect();
    let blank = 0.44 * bbox.w / letters.len().max(1) as f32;
    let gap = |other: Option<&Expr>, before: bool| {
        other.is_none_or(|other| {
            let other = other.bbox();
            let gap = match before {
                true => bbox.x - other.right(),
                false => other.x - bbox.right(),
            };
            gap >= blank
        })
    };
    // Such as the dxdy of an integral.
    let steps = letters.len().is_multiple_of(2) && letters.iter().step_by(2).all(|c| *c == 'd');
    let word = letters.iter().all(|c| c.is_alphabetic())
        && !steps
        && (is_prose_word(text) || short.contains(&text.as_str()));
    let apart = gap(at.checked_sub(1).map(|at| &items[at]), true) && gap(items.get(at + 1), false);
    (word && apart).then_some(text)
}

/// Serialize a recovered `Expr` tree into clean, literal LaTeX without
/// algebraic simplification.
pub fn expr_to_latex(expr: &Expr) -> String {
    match expr {
        Expr::Atom { text, .. } => encode_atom(text),
        Expr::Frac { num, den, .. } => {
            format!("\\frac{{{}}}{{{}}}", expr_to_latex(num), expr_to_latex(den))
        }
        Expr::Sqrt { index, body, .. } => match index {
            Some(i) => format!("\\sqrt[{}]{{{}}}", expr_to_latex(i), expr_to_latex(body)),
            None => format!("\\sqrt{{{}}}", expr_to_latex(body)),
        },
        Expr::Script { base, sup, sub, .. } => {
            let mut out = expr_to_latex(base);
            if matches!(base.as_ref(), Expr::Script { .. }) {
                out.push_str("{}");
            }
            let raised = sup.as_deref().map(expr_to_latex).unwrap_or_default();
            let power = raised.trim_start_matches('\'');
            out.push_str(&raised[..raised.len() - power.len()]);
            if let Some(s) = sub {
                out.push_str(&format!("_{{{}}}", expr_to_latex(s)));
            }
            if !power.is_empty() {
                out.push_str(&format!("^{{{}}}", power.trim_start()));
            }
            out
        }
        Expr::BigOp {
            op, lower, upper, ..
        } => {
            let mut out = op.clone();
            if let Some(l) = lower {
                out.push_str(&format!("_{{{}}}", expr_to_latex(l)));
            }
            if let Some(u) = upper {
                out.push_str(&format!("^{{{}}}", expr_to_latex(u)));
            }
            out
        }
        Expr::Fenced {
            open, close, body, ..
        } => {
            let (open, body) = (fence_cmd(open), expr_to_latex(body));
            // A letter would go on with the name of the bracket.
            let named = open.ends_with(|c: char| c.is_ascii_alphabetic());
            let gap = named && body.starts_with(|c: char| c.is_ascii_alphabetic());
            format!(
                "\\left{open}{}{body}\\right{}",
                if gap { " " } else { "" },
                fence_cmd(close)
            )
        }
        Expr::Brace {
            under, body, note, ..
        } => {
            let cmd = if *under {
                "\\underbrace"
            } else {
                "\\overbrace"
            };
            match note {
                Some(n) => {
                    let op = if *under { "_" } else { "^" };
                    format!(
                        "{cmd}{{{}}}{op}{{{}}}",
                        expr_to_latex(body),
                        expr_to_latex(n)
                    )
                }
                None => format!("{cmd}{{{}}}", expr_to_latex(body)),
            }
        }
        Expr::Seq { items, .. } => {
            let mut out = String::new();
            let mut words = false;
            for (at, item) in items.iter().enumerate() {
                if let Some(word) = speech(items, at) {
                    match out.strip_suffix('}').filter(|_| words).map(str::len) {
                        Some(end) => out.truncate(end),
                        None => out.push_str(if out.is_empty() {
                            "\\text{"
                        } else {
                            " \\text{ "
                        }),
                    }
                    if words {
                        out.push(' ');
                    }
                    out.push_str(word);
                    out.push('}');
                    words = true;
                    continue;
                }
                if words {
                    out.insert(out.len() - 1, ' ');
                    words = false;
                }
                // The pieces of a long stroke are one sign.
                if let (
                    Expr::Atom { text, bbox, .. },
                    Some(Expr::Atom {
                        text: own,
                        bbox: last,
                        ..
                    }),
                ) = (item, at.checked_sub(1).map(|last| &items[last]))
                    && text == own
                    && matches!(text.as_str(), "|" | "‖")
                    && (bbox.x - last.x).abs() < 0.5
                {
                    continue;
                }
                let piece = expr_to_latex(item);
                if piece.is_empty() {
                    continue;
                }
                if !out.is_empty() {
                    let no_space_before =
                        matches!(piece.as_str(), "," | "." | ";" | ":" | ")" | "]" | "\\}");
                    let decimal_join = out.ends_with('.')
                        && out.len() >= 2
                        && out.as_bytes()[out.len() - 2].is_ascii_digit()
                        && piece.starts_with(|c: char| c.is_ascii_digit());
                    let no_space_after = out.ends_with(['(', '[', '{']) || decimal_join;
                    if !no_space_before && !no_space_after {
                        out.push(' ');
                    }
                }
                out.push_str(&piece);
            }
            out
        }
    }
}

/// Format a `Formula` element for Markdown output.
pub fn format_markdown(formula: &Formula, plain: bool) -> String {
    if plain {
        match &formula.label {
            Some(label) => format!("{} {}", formula.latex, label.text),
            None => formula.latex.clone(),
        }
    } else if formula.display {
        match &formula.label {
            Some(label) if label.text == format!("({})", label.key) => {
                format!("$${} \\tag{{{}}}$$", formula.latex, label.key)
            }
            Some(label) => format!("$${} \\tag*{{{}}}$$", formula.latex, label.text),
            None => format!("$${}$$", formula.latex),
        }
    } else {
        format!("${}$", formula.latex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{DocumentInput, Font, PageInput, Role, reconstruct};

    /// A font for the letters of formulas.
    fn letters() -> Font {
        Font {
            name: "CMMI10".into(),
            ..Font::default()
        }
    }

    fn word(text: &str, x: f32, y: f32, w: f32, h: f32, baseline: f32) -> Word {
        Word {
            text: text.into(),
            bbox: Rect::new(x, y, w, h),
            size: 10.91,
            baseline,
            ..Word::default()
        }
    }

    #[test]
    fn fraction_bar_reach_distinguishes_the_opening_pair_and_isolates_label() {
        // Setting 1: \frac{x+1}{y}   (7)
        let page1 = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Consider", 72.0, 75.0, 44.0, 8.0, 83.0),
                word("the", 120.0, 75.0, 16.0, 8.0, 83.0),
                word("ratio.", 140.0, 75.0, 26.0, 8.0, 83.0),
                word("x", 293.8, 99.7, 5.4, 4.9, 104.53),
                word("+", 302.8, 98.2, 7.3, 7.3, 104.53),
                word("1", 314.0, 97.3, 3.6, 7.3, 104.53),
                word("y", 303.4, 114.6, 5.0, 7.0, 119.40),
                word("(7)", 527.1, 103.7, 11.8, 10.9, 111.92),
                word("From", 72.0, 129.0, 26.0, 8.0, 137.17),
                word("equation", 102.0, 129.0, 40.0, 8.0, 137.17),
                word("(7)", 145.7, 129.0, 11.8, 10.9, 137.17),
                word("above.", 161.0, 129.0, 30.0, 8.0, 137.17),
            ],
            rules: vec![Rect::new(293.05, 109.19, 25.90, 0.0)],
            ..PageInput::default()
        };
        let doc1 = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page1],
            outline: vec![],
        });
        assert!(doc1.stats.accounted());
        let f1 = doc1
            .elements
            .iter()
            .find(|e| e.role == Role::Formula)
            .expect("setting 1 formula");
        let formula1 = f1.formula.as_ref().unwrap();
        assert_eq!(formula1.latex, "\\frac{x + 1}{y}");
        let lbl1 = formula1.label.as_ref().expect("label (7)");
        assert_eq!(lbl1.text, "(7)");
        assert_eq!(lbl1.key, "7");
        assert_eq!(lbl1.words, vec![7]);
        let mut tree_words1 = Vec::new();
        formula1.tree.collect_words(&mut tree_words1);
        assert!(
            !tree_words1.contains(&7),
            "equation number must not enter tree"
        );

        // Setting 2: x + \frac{1}{y}   (7)
        let page2 = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Consider", 72.0, 75.0, 44.0, 8.0, 83.0),
                word("the", 120.0, 75.0, 16.0, 8.0, 83.0),
                word("sum.", 140.0, 75.0, 22.0, 8.0, 83.0),
                word("x", 292.5, 106.6, 5.4, 4.9, 111.45),
                word("+", 301.4, 105.1, 7.3, 7.3, 111.45),
                word("1", 314.0, 96.8, 3.6, 7.3, 104.07),
                word("y", 313.2, 114.1, 5.0, 7.0, 118.93),
                word("(7)", 527.1, 103.3, 11.8, 10.9, 111.45),
                word("From", 72.0, 133.0, 26.0, 8.0, 141.19),
                word("equation", 102.0, 133.0, 40.0, 8.0, 141.19),
                word("(7)", 147.1, 133.0, 11.8, 10.9, 141.19),
                word("above.", 162.0, 133.0, 30.0, 8.0, 141.19),
            ],
            rules: vec![Rect::new(312.48, 108.72, 6.61, 0.0)],
            ..PageInput::default()
        };
        let doc2 = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page2],
            outline: vec![],
        });
        assert!(doc2.stats.accounted());
        let f2 = doc2
            .elements
            .iter()
            .find(|e| e.role == Role::Formula)
            .expect("setting 2 formula");
        let formula2 = f2.formula.as_ref().unwrap();
        assert_eq!(formula2.latex, "x + \\frac{1}{y}");
        assert_eq!(formula2.label.as_ref().unwrap().key, "7");
        assert_ne!(formula1.latex, formula2.latex);
    }

    #[test]
    fn prose_underline_and_currency_amounts_are_not_misread_as_fractions() {
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Summary", 72.6, 133.3, 44.9, 9.9, 140.95),
                word("of", 121.7, 133.3, 9.0, 7.8, 140.95),
                word("Charges", 134.4, 133.3, 37.3, 9.9, 140.95),
                word("Subtotal", 72.6, 146.3, 40.0, 8.8, 154.50),
                word("before", 116.0, 146.3, 29.0, 8.8, 154.50),
                word("tax", 149.1, 147.8, 15.1, 6.8, 154.50),
                word("is", 168.0, 146.3, 8.0, 8.8, 154.50),
                word("$12.50", 179.7, 146.3, 29.2, 8.8, 154.50),
                word("and", 212.0, 146.3, 18.0, 8.8, 154.50),
                word("shipping", 234.0, 146.3, 40.0, 8.8, 154.50),
                word("is", 278.0, 146.3, 8.0, 8.8, 154.50),
                word("$3.50.", 290.0, 146.3, 28.0, 8.8, 154.50),
            ],
            rules: vec![Rect::new(71.56, 144.60, 100.99, 0.0)],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        assert!(
            doc.elements.iter().all(|e| e.role != Role::Formula),
            "underlined heading above prose must not become a formula"
        );
    }

    #[test]
    fn bitmap_image_fraction_bar_and_left_margin_label() {
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Consider", 72.0, 75.0, 44.0, 8.0, 83.0),
                word("this", 120.0, 75.0, 18.0, 8.0, 83.0),
                word("limit.", 142.0, 75.0, 22.0, 8.0, 83.0),
                word("(4.1)", 72.0, 103.7, 20.0, 10.9, 111.92),
                word("Dv", 298.0, 97.3, 14.0, 7.3, 104.53),
                word("ν", 302.5, 114.6, 5.0, 7.0, 119.40),
                word("where", 72.0, 130.0, 28.0, 8.0, 138.0),
                word("D", 104.0, 130.0, 8.0, 8.0, 138.0),
                word("is", 116.0, 130.0, 8.0, 8.0, 138.0),
                word("diameter.", 128.0, 130.0, 44.0, 8.0, 138.0),
            ],
            images: vec![Rect::new(297.0, 109.1, 16.0, 0.48)],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        let f = doc
            .elements
            .iter()
            .find(|e| e.role == Role::Formula)
            .expect("bitmap rule formula");
        let formula = f.formula.as_ref().unwrap();
        assert_eq!(formula.latex, "\\frac{Dv}{\\nu}");
        let lbl = formula.label.as_ref().expect("left-margin label");
        assert_eq!(lbl.key, "4.1");
        assert_eq!(lbl.words, vec![3]);
        let mut tree_words = Vec::new();
        formula.tree.collect_words(&mut tree_words);
        assert!(!tree_words.contains(&3));
    }

    #[test]
    fn a_formula_with_an_unread_sign_stays_words_and_goes_to_review() {
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Next", 72.0, 75.0, 24.0, 8.0, 83.0),
                word("equation:", 100.0, 75.0, 40.0, 8.0, 83.0),
                word("x\u{FFFD}1", 293.8, 97.3, 18.0, 7.3, 104.53),
                word("y", 300.0, 114.6, 5.0, 7.0, 119.40),
                word("follows.", 72.0, 130.0, 34.0, 8.0, 138.0),
            ],
            rules: vec![Rect::new(293.0, 109.2, 20.0, 0.4)],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        assert!(doc.elements.iter().all(|e| e.role != Role::Formula));
        assert_eq!(doc.routing[0].tier, crate::layout::Tier::Review);
        let unread = Rect::new(293.8, 97.3, 18.0, 7.3);
        let regions = &doc.routing[0].regions;
        assert!(
            regions
                .iter()
                .any(|r| r.intersection_area(&unread) > 0.9 * unread.area())
        );
    }

    #[test]
    fn indices_keep_their_order() {
        let run = |start, end, lowered, behind| ScriptRun {
            start,
            end,
            lowered,
            inner: None,
            behind,
        };
        let latex = |text: &str, scripts: Vec<ScriptRun>| {
            let mut word = word(text, 100.0, 100.0, 30.0, 10.0, 108.0);
            word.scripts = scripts;
            expr_to_latex(&word_to_expr(0, &word))
        };
        let tensor = |behind| {
            let runs = vec![run(1, 3, false, false), run(3, 5, true, behind)];
            latex("Rμν", runs)
        };
        assert_eq!(tensor(true), "R^{\\mu}{}_{\\nu}");
        assert_eq!(tensor(false), "R_{\\nu}^{\\mu}");
        // A typewritten charge stands behind the number of atoms and is no index.
        let charge = latex("SO42", vec![run(2, 3, true, false), run(3, 4, false, true)]);
        assert_eq!(charge, "SO_{4}^{2}");
    }

    #[test]
    fn the_middle_row_of_a_matrix_is_no_formula() {
        let mut words = vec![
            word("Next", 72.0, 95.0, 24.0, 8.0, 103.0),
            word("f", 227.0, 155.0, 4.6, 8.4, 163.4),
            word("=", 235.9, 157.9, 8.0, 5.1, 163.4),
            word("(8)", 485.6, 154.4, 12.6, 12.0, 163.4),
        ];
        for (row, y) in [140.5, 154.9, 169.4].into_iter().enumerate() {
            let text = format!("A{row}");
            words.push(word(&text, 285.4, y, 17.7, 8.4, y + 8.5));
        }
        for x in [251.8, 333.2] {
            words.push(word("⎡", x, 138.9, 4.0, 21.5, 139.4));
            words.push(word("⎣", x, 160.4, 4.0, 21.5, 160.9));
        }
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![PageInput {
                number: 1,
                width: 612.0,
                height: 792.0,
                words,
                ..PageInput::default()
            }],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        assert!(doc.elements.iter().all(|e| e.role != Role::Formula));
    }

    #[test]
    fn chart_gridlines_and_bare_number_stacks_are_rejected() {
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Figure", 72.0, 460.0, 30.0, 8.0, 468.0),
                word("1:", 106.0, 460.0, 10.0, 8.0, 468.0),
                word("Scores", 120.0, 460.0, 32.0, 8.0, 468.0),
                word("30", 79.0, 524.6, 9.4, 6.5, 531.1),
                word("20", 79.0, 538.3, 9.5, 6.5, 544.8),
                word("21", 150.0, 532.0, 10.0, 6.5, 538.5),
                word("16", 390.0, 532.0, 10.0, 6.5, 538.5),
                word("9", 270.0, 544.0, 5.5, 6.5, 550.5),
            ],
            rules: vec![
                Rect::new(96.4, 514.3, 418.3, 0.0),
                Rect::new(96.4, 528.0, 418.3, 0.0),
                Rect::new(96.4, 541.7, 418.3, 0.0),
                Rect::new(96.4, 555.4, 418.3, 0.0),
            ],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        assert!(
            doc.elements.iter().all(|e| e.role != Role::Formula),
            "chart gridlines and bare numeric bar labels must not become a formula"
        );
    }

    #[test]
    fn nested_fraction_inside_indexed_radical_recovers_tree() {
        let mut idx = word("3", 285.0, 95.0, 4.0, 5.0, 100.0);
        idx.size = 6.5;
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Root", 72.0, 70.0, 24.0, 8.0, 78.0),
                word("test:", 100.0, 70.0, 22.0, 8.0, 78.0),
                idx,
                word("√", 290.0, 94.0, 9.0, 28.0, 118.0),
                word("x", 301.0, 98.0, 5.4, 4.9, 103.0),
                word("+", 309.0, 97.0, 7.3, 7.3, 103.0),
                word("1", 319.0, 96.5, 4.0, 7.3, 103.0),
                word("y", 310.0, 113.0, 5.0, 7.0, 118.0),
                word("Done.", 72.0, 140.0, 24.0, 8.0, 148.0),
            ],
            rules: vec![
                Rect::new(299.0, 94.2, 26.0, 0.4),
                Rect::new(300.0, 108.0, 24.0, 0.4),
            ],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        let f = doc
            .elements
            .iter()
            .find(|e| e.role == Role::Formula)
            .expect("indexed radical formula");
        let formula = f.formula.as_ref().unwrap();
        assert_eq!(formula.latex, "\\sqrt[3]{\\frac{x + 1}{y}}");
    }

    #[test]
    fn nested_exponent_recovers_power_tower() {
        let mut two = word("2", 295.0, 92.0, 4.0, 5.2, 97.2);
        two.size = 7.0;
        let mut n = word("n", 299.5, 89.0, 3.6, 4.0, 93.0);
        n.size = 5.2;
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Tower", 72.0, 60.0, 26.0, 8.0, 68.0),
                word("test:", 102.0, 60.0, 20.0, 8.0, 68.0),
                word("x", 289.0, 96.0, 5.4, 5.0, 101.0),
                two,
                n,
                word("y", 294.0, 113.0, 5.0, 6.8, 118.0),
                word("Done.", 72.0, 145.0, 24.0, 8.0, 153.0),
            ],
            rules: vec![Rect::new(288.0, 107.0, 16.5, 0.4)],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        let f = doc
            .elements
            .iter()
            .find(|e| e.role == Role::Formula)
            .expect("nested exponent formula");
        assert_eq!(f.formula.as_ref().unwrap().latex, "\\frac{x^{2^{n}}}{y}");
    }

    #[test]
    fn underbrace_around_fraction_and_beside_term_never_invents_division() {
        let mut ratio = word("ratio", 275.0, 130.0, 18.0, 6.0, 136.0);
        ratio.size = 7.0;
        let mut k = word("k", 322.0, 121.0, 4.0, 5.5, 126.5);
        k.size = 7.0;
        let mut copies = word("copies", 328.0, 121.0, 22.0, 5.5, 126.5);
        copies.size = 7.0;
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Brace", 72.0, 60.0, 24.0, 8.0, 68.0),
                word("test:", 100.0, 60.0, 20.0, 8.0, 68.0),
                word("x", 272.0, 97.0, 5.0, 5.0, 102.0),
                word("+", 279.0, 96.0, 6.0, 6.0, 102.0),
                word("1", 287.0, 96.0, 4.5, 6.0, 102.0),
                word("y", 280.0, 113.0, 5.0, 6.5, 119.5),
                word("⏞", 271.0, 122.0, 4.5, 3.0, 125.0),
                word("⏟", 278.5, 124.2, 4.5, 3.0, 127.2),
                word("⏟", 283.0, 124.2, 4.5, 3.0, 127.2),
                word("⏞", 290.5, 122.0, 4.5, 3.0, 125.0),
                ratio,
                word("+", 305.0, 104.0, 6.5, 6.5, 110.5),
                word("a", 326.0, 105.0, 5.0, 5.0, 110.0),
                word("+", 333.0, 104.0, 6.0, 6.0, 110.0),
                word("b", 341.0, 104.0, 4.5, 6.0, 110.0),
                word("⏞", 325.0, 113.5, 4.5, 3.0, 116.5),
                word("⏟", 331.5, 115.6, 4.5, 3.0, 118.6),
                word("⏟", 336.0, 115.6, 4.5, 3.0, 118.6),
                word("⏞", 342.5, 113.5, 4.5, 3.0, 116.5),
                k,
                copies,
                word("Done.", 72.0, 165.0, 24.0, 8.0, 173.0),
            ],
            rules: vec![
                Rect::new(272.0, 108.5, 21.0, 0.4),
                Rect::new(275.5, 124.7, 3.5, 0.4),
                Rect::new(287.0, 124.7, 3.5, 0.4),
                Rect::new(329.5, 116.1, 2.5, 0.4),
                Rect::new(340.0, 116.1, 2.5, 0.4),
            ],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        let f = doc
            .elements
            .iter()
            .find(|e| e.role == Role::Formula)
            .expect("brace formula");
        let formula = f.formula.as_ref().unwrap();
        assert_eq!(
            formula.latex,
            "\\underbrace{\\frac{x + 1}{y}}_{ratio} + \\underbrace{a + b}_{k \\text{ copies}}"
        );
    }

    #[test]
    fn narrow_fraction_over_radical_and_decimal_fraction_are_preserved() {
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Flow", 72.0, 60.0, 22.0, 8.0, 68.0),
                word("law:", 98.0, 60.0, 18.0, 8.0, 68.0),
                word("1", 246.0, 96.0, 4.5, 6.5, 102.5),
                word("√", 240.5, 108.3, 8.5, 9.0, 117.3),
                word("w", 249.5, 110.5, 7.0, 5.5, 116.0),
                word("=", 264.0, 104.0, 6.5, 4.0, 108.0),
                word("5", 278.0, 96.0, 4.8, 6.5, 102.5),
                word(".", 283.1, 101.2, 2.0, 1.3, 102.5),
                word("6", 285.4, 96.0, 4.8, 6.5, 102.5),
                word("k", 281.5, 110.5, 5.0, 6.5, 117.0),
                word("Done.", 72.0, 150.0, 24.0, 8.0, 158.0),
            ],
            rules: vec![
                Rect::new(239.3, 106.3, 18.1, 0.4),
                Rect::new(248.4, 108.5, 9.0, 0.4),
                Rect::new(277.5, 106.3, 13.5, 0.4),
            ],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        let f = doc
            .elements
            .iter()
            .find(|e| e.role == Role::Formula)
            .expect("radical denominator formula");
        let formula = f.formula.as_ref().unwrap();
        assert_eq!(formula.latex, "\\frac{1}{\\sqrt{w}} = \\frac{5.6}{k}");
    }

    #[test]
    fn a_bar_with_a_remark_under_it_stays_words() {
        let mut k = word("k", 298.0, 116.0, 4.0, 5.5, 121.5);
        k.size = 7.0;
        let mut copies = word("copies", 304.0, 116.0, 22.0, 5.5, 121.5);
        copies.size = 7.0;
        let page = PageInput {
            number: 1,
            width: 612.0,
            height: 792.0,
            words: vec![
                word("Degraded", 72.0, 60.0, 40.0, 8.0, 68.0),
                word("rule:", 116.0, 60.0, 20.0, 8.0, 68.0),
                word("F", 295.0, 99.0, 6.5, 7.0, 106.0),
                word("+", 304.0, 99.0, 6.0, 6.0, 105.0),
                word("b", 313.0, 99.0, 5.0, 7.0, 106.0),
                k,
                copies,
                word("Done.", 72.0, 150.0, 24.0, 8.0, 158.0),
            ],
            rules: vec![Rect::new(293.0, 111.5, 36.0, 0.5)],
            ..PageInput::default()
        };
        let doc = reconstruct(&DocumentInput {
            format: "pdf".into(),
            fonts: vec![letters()],
            pages: vec![page],
            outline: vec![],
        });
        assert!(doc.stats.accounted());
        assert!(doc.elements.iter().all(|e| e.role != Role::Formula));
        let text = crate::layout::markdown(&doc, crate::layout::RenderOptions::plain());
        assert!(text.contains("F + b"), "{text}");
        assert!(text.contains("k copies"), "{text}");
    }
}
