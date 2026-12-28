//! Whole-document heading hierarchy reconstruction, passage extents and provenance.
//!
//! Assigns every heading an explicit parent link, ancestor path, governed element/page
//! span, decision source, confidence, and plausible alternative parents when typography
//! or numbering leaves a genuine choice.
use super::{DocumentInput, Element, Evidence, Origin, Role};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Primary evidence that established a heading's parent link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HierarchySource {
    DocumentTitle,
    DeclaredBookmark,
    UnmatchedBookmark,
    NumberedPath,
    SiblingSequence,
    MacroDivision,
    AttachmentBoundary,
    TableOfContents,
    Indentation,
    Typography,
    FrontMatter,
    ManualEdit,
}

/// Another plausible parent when the printed cues leave genuine ambiguity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ParentAlternative {
    /// Reading order of the alternative parent heading, or `None` for document root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_order: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub score: f32,
    pub reason: String,
}

/// One node in the reconstructed document hierarchy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HierarchyNode {
    /// Reading order (`Element::order`) of this heading.
    pub order: u32,
    pub element_id: String,
    pub page: u32,
    pub title: String,
    /// True 1-based depth in the reconstructed tree (not capped at Markdown's 6).
    pub depth: u8,
    /// Reading order of the immediate governing parent heading, or `None` at root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_order: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// Reading orders of all ancestor headings from outermost to immediate parent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ancestor_orders: Vec<u32>,
    /// How many pages back the immediate parent heading begins (0 if same page or root).
    #[serde(default)]
    pub parent_distance_pages: u32,
    /// First and last element reading orders governed by this heading (inclusive).
    pub start_order: u32,
    pub end_order: u32,
    /// First and last 1-based PDF pages governed by this heading (inclusive).
    pub start_page: u32,
    pub end_page: u32,
    pub source: HierarchySource,
    pub confidence: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uncertain: bool,
    /// True when this node represents an author-declared PDF bookmark whose heading
    /// text is absent from the extracted text layer (e.g. a rasterized/bitmap heading).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing_from_text: bool,
    /// Baseline Markdown/block level projected in Studio so manual level edits can be
    /// distinguished from untouched headings whose true depth exceeds Markdown's 6-level cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projected_level: Option<u8>,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<ParentAlternative>,
}

/// Read-only whole-document outline tree with extents and uncertainty.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Hierarchy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_order: Option<u32>,
    pub nodes: Vec<HierarchyNode>,
}

impl Hierarchy {
    /// Return the governing heading chain (outermost first) for any element reading order.
    pub fn governing_chain(&self, element_order: u32) -> Vec<&HierarchyNode> {
        let mut chain: Vec<&HierarchyNode> = self
            .nodes
            .iter()
            .filter(|n| n.start_order <= element_order && element_order <= n.end_order)
            .collect();
        chain.sort_by_key(|n| (n.depth, n.order));
        chain
    }

    /// Return the innermost governing heading for an element reading order.
    pub fn governing_section(&self, element_order: u32) -> Option<&HierarchyNode> {
        self.nodes
            .iter()
            .filter(|n| n.start_order <= element_order && element_order <= n.end_order)
            .max_by_key(|n| (n.depth, n.order))
    }

    pub fn node_by_order(&self, order: u32) -> Option<&HierarchyNode> {
        self.nodes.iter().find(|n| n.order == order)
    }
}

// -----------------------------------------------------------------------------
// Structural marker parsing (macro divisions, attachments, dotted paths, counters)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum MacroKind {
    Book = 0,
    Part = 1,
    Chapter = 2,
    Article = 3,
    Section = 4,
    Attachment = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum CounterFamily {
    RomanUpper,
    AlphaUpper,
    ArabicDot,
    ArabicBare,
    AlphaLower,
    RomanLower,
    ParenArabic,
    ParenAlphaUpper,
    ParenAlphaLower,
    ParenRomanLower,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MarkerKind {
    /// Named division ("Part One", "Chapter 2", "Article IV", "Section 3", "Exhibit A").
    Macro {
        kind: MacroKind,
        word: String,
        value: Option<u32>,
        letter: Option<char>,
        sub_path: Vec<u16>,
    },
    /// Multi-segment dotted numeric path ("1.2", "5.6.1.1").
    DecimalPath(Vec<u16>),
    /// Letter-prefixed appendix path ("A.1", "B.2.1").
    AlphaDecimalPath(char, Vec<u16>),
    /// Single-level counter ("I.", "A.", "1.", "a.", "(1)", "(a)", "(i)").
    Counter {
        family: CounterFamily,
        value: u32,
        ambiguous_roman: bool,
    },
}

fn is_valid_roman(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 12 {
        return None;
    }
    let upper = s.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    let val = |b: u8| -> Option<u32> {
        match b {
            b'I' => Some(1),
            b'V' => Some(5),
            b'X' => Some(10),
            b'L' => Some(50),
            b'C' => Some(100),
            b'D' => Some(500),
            b'M' => Some(1000),
            _ => None,
        }
    };
    let mut total = 0u32;
    let mut i = 0;
    while i < bytes.len() {
        let a = val(bytes[i])?;
        if i + 1 < bytes.len() {
            let b = val(bytes[i + 1])?;
            if a < b {
                total += b - a;
                i += 2;
                continue;
            }
        }
        total += a;
        i += 1;
    }
    if total == 0 || total > 1000 {
        return None;
    }
    // Canonical round-trip prevents words like "CIVIL" or "DIM" from passing as Roman.
    if to_roman(total) == upper {
        Some(total)
    } else {
        None
    }
}

fn to_roman(mut n: u32) -> String {
    const TABLE: &[(u32, &str)] = &[
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for &(v, sym) in TABLE {
        while n >= v {
            out.push_str(sym);
            n -= v;
        }
    }
    out
}

fn number_word(s: &str) -> Option<u32> {
    match s.to_ascii_lowercase().as_str() {
        "one" | "first" => Some(1),
        "two" | "second" => Some(2),
        "three" | "third" => Some(3),
        "four" | "fourth" => Some(4),
        "five" | "fifth" => Some(5),
        "six" | "sixth" => Some(6),
        "seven" | "seventh" => Some(7),
        "eight" | "eighth" => Some(8),
        "nine" | "ninth" => Some(9),
        "ten" | "tenth" => Some(10),
        "eleven" | "eleventh" => Some(11),
        "twelve" | "twelfth" => Some(12),
        "thirteen" => Some(13),
        "fourteen" => Some(14),
        "fifteen" => Some(15),
        "sixteen" => Some(16),
        "seventeen" => Some(17),
        "eighteen" => Some(18),
        "nineteen" => Some(19),
        "twenty" => Some(20),
        _ => None,
    }
}

fn parse_decimal_parts(token: &str) -> Option<Vec<u16>> {
    let mut parts = Vec::new();
    for part in token.split('.') {
        if part.is_empty()
            || part.len() > 3
            || part.starts_with('0')
            || !part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        parts.push(part.parse::<u16>().ok()?);
        if parts.len() > 6 {
            return None;
        }
    }
    (!parts.is_empty()).then_some(parts)
}

fn parse_alpha_decimal(token: &str) -> Option<(char, Vec<u16>)> {
    let (head, tail) = token.split_once('.')?;
    if head.len() != 1 {
        return None;
    }
    let ch = head.chars().next()?;
    if !ch.is_ascii_uppercase() {
        return None;
    }
    let parts = parse_decimal_parts(tail)?;
    Some((ch, parts))
}

fn parse_marker(text: &str) -> Option<MarkerKind> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut words = trimmed.split_whitespace();
    let first = words.next()?;
    let second = words.next();

    // 1. Named macro divisions & attachments
    let lower_first = first.trim_end_matches(['.', ':']).to_ascii_lowercase();
    let macro_kind = match lower_first.as_str() {
        "book" | "volume" | "vol" => Some(MacroKind::Book),
        "part" | "title" => Some(MacroKind::Part),
        "chapter" | "ch" | "division" => Some(MacroKind::Chapter),
        "article" | "art" => Some(MacroKind::Article),
        "section" | "sec" | "rule" | "clause" | "subdivision" => Some(MacroKind::Section),
        "appendix" | "annex" | "exhibit" | "schedule" | "attachment" | "addendum" => {
            Some(MacroKind::Attachment)
        }
        _ => None,
    };
    if let Some(kind) = macro_kind {
        // Standalone attachment ("APPENDIX", "Appendix:") is valid.
        if kind == MacroKind::Attachment && second.is_none() {
            return Some(MarkerKind::Macro {
                kind,
                word: lower_first,
                value: None,
                letter: None,
                sub_path: Vec::new(),
            });
        }
        if let Some(next_tok) = second {
            let clean = next_tok.trim_end_matches(['.', ':', ',', ';', '—', '–', '-', ')']);
            // Reject hyphenated compounds like "Part-Year" (handled because first wouldn't match)
            // and ordinary words like "Part of the..." or "Rule Definition".
            if let Some(parts) = parse_decimal_parts(clean) {
                return Some(MarkerKind::Macro {
                    kind,
                    word: lower_first,
                    value: Some(u32::from(parts[0])),
                    letter: None,
                    sub_path: parts,
                });
            }
            if let Some((ch, parts)) = parse_alpha_decimal(clean) {
                return Some(MarkerKind::Macro {
                    kind,
                    word: lower_first,
                    value: Some((ch as u8 - b'A' + 1) as u32),
                    letter: Some(ch),
                    sub_path: parts,
                });
            }
            if let Some(v) = is_valid_roman(clean)
                && (clean.len() > 1 || clean.bytes().all(|b| b.is_ascii_uppercase()))
            {
                let letter = (clean.len() == 1 && clean.bytes().all(|b| b.is_ascii_uppercase()))
                    .then(|| clean.chars().next().unwrap());
                return Some(MarkerKind::Macro {
                    kind,
                    word: lower_first,
                    value: Some(v),
                    letter,
                    sub_path: Vec::new(),
                });
            }
            if clean.len() == 1 && clean.bytes().all(|b| b.is_ascii_uppercase()) {
                let ch = clean.chars().next().unwrap();
                return Some(MarkerKind::Macro {
                    kind,
                    word: lower_first,
                    value: Some((ch as u8 - b'A' + 1) as u32),
                    letter: Some(ch),
                    sub_path: Vec::new(),
                });
            }
            if let Some(v) = number_word(clean) {
                return Some(MarkerKind::Macro {
                    kind,
                    word: lower_first,
                    value: Some(v),
                    letter: None,
                    sub_path: Vec::new(),
                });
            }
            // Hyphenated attachment/division identifiers such as "Exhibit A-1", "Schedule B-12", "Annex IV-A".
            if clean.contains('-')
                && clean.len() <= 16
                && clean
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
                && clean.bytes().any(|b| b.is_ascii_digit())
            {
                let first_seg = clean.split('-').next().unwrap_or("");
                let letter = (first_seg.len() == 1
                    && first_seg.bytes().all(|b| b.is_ascii_uppercase()))
                .then(|| first_seg.chars().next().unwrap());
                let val = letter
                    .map(|ch| (ch as u8 - b'A' + 1) as u32)
                    .or_else(|| first_seg.parse::<u32>().ok())
                    .or_else(|| is_valid_roman(first_seg));
                if val.is_some() {
                    return Some(MarkerKind::Macro {
                        kind,
                        word: lower_first,
                        value: val,
                        letter,
                        sub_path: Vec::new(),
                    });
                }
            }
        }
    }

    // Section symbol "§ 12.1" or "§12"
    if let Some(after_sym) = first.strip_prefix('§') {
        let tok = if after_sym.is_empty() {
            second.unwrap_or("")
        } else {
            after_sym.trim_start_matches('§')
        };
        let clean = tok.trim_end_matches(['.', ':', ')']);
        if let Some(parts) = parse_decimal_parts(clean) {
            return Some(MarkerKind::Macro {
                kind: MacroKind::Section,
                word: "section".into(),
                value: Some(u32::from(parts[0])),
                letter: None,
                sub_path: parts,
            });
        }
    }

    // 2. Parenthesized counters: "(1)", "(a)", "(i)", "(A)"
    if first.starts_with('(') && first.ends_with(')') && first.len() >= 3 && second.is_some() {
        let inner = &first[1..first.len() - 1];
        if !inner.is_empty() && inner.len() <= 3 && inner.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(v) = inner.parse::<u32>()
                && v > 0
            {
                return Some(MarkerKind::Counter {
                    family: CounterFamily::ParenArabic,
                    value: v,
                    ambiguous_roman: false,
                });
            }
        } else if inner.len() == 1 && inner.bytes().all(|b| b.is_ascii_lowercase()) {
            let ch = inner.as_bytes()[0];
            let amb = matches!(ch, b'i' | b'v' | b'x' | b'l' | b'c' | b'd' | b'm');
            return Some(MarkerKind::Counter {
                family: CounterFamily::ParenAlphaLower,
                value: (ch - b'a' + 1) as u32,
                ambiguous_roman: amb,
            });
        } else if inner.len() == 1 && inner.bytes().all(|b| b.is_ascii_uppercase()) {
            let ch = inner.as_bytes()[0];
            return Some(MarkerKind::Counter {
                family: CounterFamily::ParenAlphaUpper,
                value: (ch - b'A' + 1) as u32,
                ambiguous_roman: false,
            });
        } else if inner.bytes().all(|b| b.is_ascii_lowercase())
            && let Some(v) = is_valid_roman(inner)
        {
            return Some(MarkerKind::Counter {
                family: CounterFamily::ParenRomanLower,
                value: v,
                ambiguous_roman: false,
            });
        }
    }

    // 3. Dotted decimal & letter-prefixed appendix paths ("1.2", "5.6.1.1", "A.1", "B.2.1")
    let clean = first.trim_end_matches(['.', ')', ':']);
    let has_punct = first.len() > clean.len();
    if clean.contains('.') {
        if let Some(parts) = parse_decimal_parts(clean)
            && parts.len() >= 2
        {
            return Some(MarkerKind::DecimalPath(parts));
        }
        if let Some((ch, parts)) = parse_alpha_decimal(clean) {
            return Some(MarkerKind::AlphaDecimalPath(ch, parts));
        }
    }

    // 4. Single-level counters ("1.", "1", "A.", "a.", "IV.", "iv.")
    // Require a title token after a single-level counter so bare "2025" or "A." doesn't over-trigger.
    let has_title = second.is_some_and(|w| w.chars().any(char::is_alphabetic));
    if !has_title {
        return None;
    }
    if !clean.is_empty()
        && clean.len() <= 3
        && !clean.starts_with('0')
        && clean.bytes().all(|b| b.is_ascii_digit())
        && let Ok(v) = clean.parse::<u32>()
    {
        return Some(MarkerKind::Counter {
            family: if has_punct {
                CounterFamily::ArabicDot
            } else {
                CounterFamily::ArabicBare
            },
            value: v,
            ambiguous_roman: false,
        });
    }
    if has_punct {
        if clean.len() == 1 && clean.bytes().all(|b| b.is_ascii_uppercase()) {
            let ch = clean.as_bytes()[0];
            let amb = matches!(ch, b'I' | b'V' | b'X' | b'L' | b'C' | b'D' | b'M');
            return Some(MarkerKind::Counter {
                family: CounterFamily::AlphaUpper,
                value: (ch - b'A' + 1) as u32,
                ambiguous_roman: amb,
            });
        }
        if clean.len() == 1 && clean.bytes().all(|b| b.is_ascii_lowercase()) {
            let ch = clean.as_bytes()[0];
            let amb = matches!(ch, b'i' | b'v' | b'x' | b'l' | b'c' | b'd' | b'm');
            return Some(MarkerKind::Counter {
                family: CounterFamily::AlphaLower,
                value: (ch - b'a' + 1) as u32,
                ambiguous_roman: amb,
            });
        }
        if clean.len() > 1
            && clean.bytes().all(|b| b.is_ascii_uppercase())
            && let Some(v) = is_valid_roman(clean)
        {
            return Some(MarkerKind::Counter {
                family: CounterFamily::RomanUpper,
                value: v,
                ambiguous_roman: false,
            });
        }
        if clean.len() > 1
            && clean.bytes().all(|b| b.is_ascii_lowercase())
            && let Some(v) = is_valid_roman(clean)
        {
            return Some(MarkerKind::Counter {
                family: CounterFamily::RomanLower,
                value: v,
                ambiguous_roman: false,
            });
        }
    }
    None
}

/// Disambiguate single-letter Roman/Alpha markers and validate bare Arabic counters.
fn resolve_markers(markers: &mut [Option<MarkerKind>]) {
    let has_roman_u = markers.iter().any(|m| {
        matches!(
            m,
            Some(MarkerKind::Counter {
                family: CounterFamily::RomanUpper,
                ambiguous_roman: false,
                ..
            })
        )
    });
    let has_alpha_u = markers.iter().any(|m| {
        matches!(
            m,
            Some(MarkerKind::Counter {
                family: CounterFamily::AlphaUpper,
                ambiguous_roman: false,
                ..
            })
        )
    });
    let has_roman_l = markers.iter().any(|m| {
        matches!(
            m,
            Some(MarkerKind::Counter {
                family: CounterFamily::RomanLower,
                ambiguous_roman: false,
                ..
            })
        )
    });
    let has_alpha_l = markers.iter().any(|m| {
        matches!(
            m,
            Some(MarkerKind::Counter {
                family: CounterFamily::AlphaLower,
                ambiguous_roman: false,
                ..
            })
        )
    });
    let has_paren_roman_l = markers.iter().any(|m| {
        matches!(
            m,
            Some(MarkerKind::Counter {
                family: CounterFamily::ParenRomanLower,
                ambiguous_roman: false,
                ..
            })
        )
    });
    let has_paren_alpha_l = markers.iter().any(|m| {
        matches!(
            m,
            Some(MarkerKind::Counter {
                family: CounterFamily::ParenAlphaLower,
                ambiguous_roman: false,
                ..
            })
        )
    });

    for m in markers.iter_mut() {
        if let Some(MarkerKind::Counter {
            family,
            value,
            ambiguous_roman: true,
        }) = m
        {
            let letter_ch = match family {
                CounterFamily::AlphaUpper => (*value as u8 - 1 + b'A') as char,
                CounterFamily::AlphaLower | CounterFamily::ParenAlphaLower => {
                    (*value as u8 - 1 + b'a') as char
                }
                _ => continue,
            };
            let (has_r, has_a, target_roman) = match family {
                CounterFamily::AlphaUpper => (has_roman_u, has_alpha_u, CounterFamily::RomanUpper),
                CounterFamily::AlphaLower => (has_roman_l, has_alpha_l, CounterFamily::RomanLower),
                CounterFamily::ParenAlphaLower => (
                    has_paren_roman_l,
                    has_paren_alpha_l,
                    CounterFamily::ParenRomanLower,
                ),
                _ => continue,
            };
            let is_roman = if has_r && !has_a {
                true
            } else if has_a && !has_r {
                false
            } else {
                matches!(letter_ch, 'I' | 'i') && !has_a
            };
            if is_roman && let Some(rv) = is_valid_roman(&letter_ch.to_string()) {
                *family = target_roman;
                *value = rv;
            }
        }
    }

    // Bare Arabic ("1 Introduction", "2 Methods"): only keep if confirmed by a 1->2 sequence
    // or by a dotted child ("1.1"). Otherwise clear to avoid years ("2025 Returns") or quantities.
    let decimal_roots: HashSet<u32> = markers
        .iter()
        .filter_map(|m| match m {
            Some(MarkerKind::DecimalPath(p)) => Some(u32::from(p[0])),
            _ => None,
        })
        .collect();
    let mut bare_confirmed = vec![false; markers.len()];
    let mut seq_indices: Vec<(usize, u32)> = Vec::new();
    for (i, m) in markers.iter().enumerate() {
        if let Some(MarkerKind::Counter {
            family: CounterFamily::ArabicBare,
            value,
            ..
        }) = m
        {
            if decimal_roots.contains(value) {
                bare_confirmed[i] = true;
            }
            if *value == 1 {
                seq_indices.clear();
                seq_indices.push((i, 1));
            } else if let Some(&(_, last)) = seq_indices.last()
                && *value == last + 1
            {
                seq_indices.push((i, *value));
                for &(idx, _) in &seq_indices {
                    bare_confirmed[idx] = true;
                }
            }
        }
    }
    for (i, m) in markers.iter_mut().enumerate() {
        if matches!(
            m,
            Some(MarkerKind::Counter {
                family: CounterFamily::ArabicBare,
                ..
            })
        ) && !bare_confirmed[i]
        {
            *m = None;
        }
    }
}

// -----------------------------------------------------------------------------
// Normalization & title matching helpers
// -----------------------------------------------------------------------------

pub(super) fn norm_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(super) fn strip_leading_marker(text: &str) -> &str {
    let trimmed = text.trim();
    if parse_marker(trimmed).is_none() {
        return trimmed;
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let first = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim_start();
    let lower = first.trim_end_matches(['.', ':']).to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "book"
            | "volume"
            | "vol"
            | "part"
            | "title"
            | "chapter"
            | "ch"
            | "division"
            | "article"
            | "art"
            | "section"
            | "sec"
            | "rule"
            | "clause"
            | "subdivision"
            | "appendix"
            | "annex"
            | "exhibit"
            | "schedule"
            | "attachment"
            | "addendum"
    ) {
        return match rest.split_once(char::is_whitespace) {
            Some((_, after_id)) => {
                after_id.trim_start_matches(|c: char| c.is_whitespace() || ".:—–-".contains(c))
            }
            None => "",
        };
    }
    rest.trim_start_matches(|c: char| c.is_whitespace() || ".:—–-".contains(c))
}

fn titles_match(a: &str, b: &str) -> bool {
    let na = norm_key(a);
    let nb = norm_key(b);
    if na.len() < 3 || nb.len() < 3 {
        return false;
    }
    if na == nb {
        return true;
    }
    let sa = norm_key(strip_leading_marker(a));
    let sb = norm_key(strip_leading_marker(b));
    if sa.len() >= 4 && sb.len() >= 4 && sa == sb {
        return true;
    }
    let min_len = na.len().min(nb.len());
    let max_len = na.len().max(nb.len());
    min_len >= 6
        && min_len * 10 >= max_len * 7
        && (na.starts_with(&nb) || nb.starts_with(&na) || na.ends_with(&nb) || nb.ends_with(&na))
}

// -----------------------------------------------------------------------------
// Printed Table of Contents + Internal Link witness extraction
// -----------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct TocEntry {
    title: String,
    target_page: u32,
    rel_x: f32,
    bold: bool,
    depth: u8,
}

fn extract_toc_witnesses(
    input: &DocumentInput,
    elements: &[Element],
    headings: &[usize],
    page_geom: &HashMap<u32, (Vec<f32>, f32)>,
) -> HashMap<usize, u8> {
    let total_pages = input.pages.len() as u32;
    if total_pages < 3 || headings.is_empty() {
        return HashMap::new();
    }
    let max_toc_page = (total_pages / 4).clamp(12, 25).min(total_pages);
    let mut raw_entries: Vec<TocEntry> = Vec::new();

    // Index elements by page for fast overlap lookup.
    let mut page_elems: HashMap<u32, Vec<&Element>> = HashMap::new();
    for e in elements {
        if e.page <= max_toc_page && !e.role.furniture() && !e.text.trim().is_empty() {
            page_elems.entry(e.page).or_default().push(e);
        }
    }

    // Method 1: Internal forward links on early pages (monotonic non-decreasing targets).
    for page in input.pages.iter().filter(|p| p.number <= max_toc_page) {
        let forward: Vec<&super::Link> = page
            .links
            .iter()
            .filter(|l| {
                l.page
                    .is_some_and(|tp| tp > page.number && tp <= total_pages)
            })
            .collect();
        if forward.len() < 4 {
            continue;
        }
        let Some(elems) = page_elems.get(&page.number) else {
            continue;
        };
        let cols = page_geom
            .get(&page.number)
            .map(|(c, _)| c.as_slice())
            .unwrap_or(&[]);

        // Pair each forward link with the leftmost label on the same baseline in the same column
        // (PDF link rects frequently wrap only the right-aligned page number, not the title).
        let mut page_rows: Vec<(usize, f32, f32, bool, String, u32)> = Vec::new();
        for link in &forward {
            let Some(tp) = link.page else { continue };
            let best = elems
                .iter()
                .filter(|e| e.bbox.intersection_area(&link.rect) > 0.0)
                .max_by(|a, b| {
                    a.bbox
                        .intersection_area(&link.rect)
                        .total_cmp(&b.bbox.intersection_area(&link.rect))
                });
            let Some(el) = best else { continue };
            // Find the column that contains this element / link.
            let col_idx = column_index_for(el.bbox.x, cols);
            let col_left = cols.get(col_idx).copied().unwrap_or(el.bbox.x);
            let col_right = cols.get(col_idx + 1).copied().unwrap_or(page.width);

            // Inspect words on the exact baseline of `link.rect` inside this column to get
            // true label text and true leftmost `x` (even inside a multi-line ToC block).
            let cy = link.rect.cy();
            let tol = link.rect.h.max(8.0) * 0.65;
            let mut row_words: Vec<&super::Word> = page
                .words
                .iter()
                .filter(|w| {
                    w.excluded.is_none()
                        && (w.bbox.cy() - cy).abs() <= tol
                        && w.bbox.x >= col_left - 8.0
                        && w.bbox.x < col_right - 4.0
                })
                .collect();
            row_words.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));

            let (label_x, label_text, is_bold) = if !row_words.is_empty() {
                let lx = row_words[0].bbox.x;
                let joined = row_words
                    .iter()
                    .map(|w| w.text.trim())
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                let bold_w = row_words
                    .iter()
                    .take(3)
                    .any(|w| input.fonts.get(w.font as usize).is_some_and(|f| f.bold));
                (lx, clean_toc_label(&joined), bold_w)
            } else {
                (el.bbox.x, clean_toc_label(&el.text), el.bold)
            };

            if label_text.len() >= 3 && label_text.len() <= 140 {
                let rel_x = (label_x - col_left).max(0.0);
                page_rows.push((col_idx, link.rect.y, rel_x, is_bold, label_text, tp));
            }
        }
        if page_rows.len() < 4 {
            continue;
        }
        page_rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        // Deduplicate multiple links on the same baseline pointing to the same target page.
        let mut dedup: Vec<(usize, f32, f32, bool, String, u32)> = Vec::new();
        for row in page_rows {
            if let Some(last) = dedup.last()
                && row.0 == last.0
                && (row.1 - last.1).abs() < 4.0
                && row.5 == last.5
            {
                continue;
            }
            dedup.push(row);
        }
        if dedup.len() < 4 {
            continue;
        }
        // A genuine Table of Contents has monotonically non-decreasing target pages (>= 80%).
        let steps = dedup.len() - 1;
        let non_dec = dedup.windows(2).filter(|w| w[1].5 >= w[0].5).count();
        let distinct_targets: HashSet<u32> = dedup.iter().map(|r| r.5).collect();
        if non_dec * 5 >= steps * 4 && distinct_targets.len() >= 3 {
            for (_, _, rel_x, bold, title, tp) in dedup {
                raw_entries.push(TocEntry {
                    title,
                    target_page: tp,
                    rel_x,
                    bold,
                    depth: 1,
                });
            }
        }
    }

    if raw_entries.len() < 4 {
        return HashMap::new();
    }

    // Cluster column-relative ToC indents into depths 1..=5 (tolerance 5pt).
    let mut xs: Vec<f32> = raw_entries.iter().map(|e| e.rel_x).collect();
    xs.sort_by(f32::total_cmp);
    let mut stops: Vec<f32> = Vec::new();
    for x in xs {
        if stops.last().is_none_or(|&s| x - s > 5.0) {
            stops.push(x);
        }
    }
    let has_bold_contrast =
        raw_entries.iter().any(|e| e.bold) && raw_entries.iter().any(|e| !e.bold);

    // If the ToC has only one indent stop AND no bold/regular contrast, it does not encode
    // relative depth — do not force all matched headings to depth 1.
    if stops.len() < 2 && !has_bold_contrast {
        return HashMap::new();
    }

    for entry in &mut raw_entries {
        if stops.len() >= 2 {
            let tier = stops
                .iter()
                .enumerate()
                .min_by(|a, b| {
                    (entry.rel_x - *a.1)
                        .abs()
                        .total_cmp(&(entry.rel_x - *b.1).abs())
                })
                .map_or(0, |(idx, _)| idx);
            let bold_shift = usize::from(has_bold_contrast && tier == 0 && !entry.bold);
            entry.depth = ((tier + bold_shift) as u8 + 1).min(6);
        } else {
            entry.depth = if entry.bold { 1 } else { 2 };
        }
    }

    // Match ToC entries to body headings on their target page.
    let mut by_page: HashMap<u32, Vec<usize>> = HashMap::new();
    for (hi, &ei) in headings.iter().enumerate() {
        by_page.entry(elements[ei].page).or_default().push(hi);
    }
    let mut result = HashMap::new();
    for entry in &raw_entries {
        if let Some(cands) = by_page.get(&entry.target_page)
            && let Some(&hi) = cands.iter().find(|&&hi| {
                !result.contains_key(&hi)
                    && titles_match(&elements[headings[hi]].text, &entry.title)
            })
        {
            result.insert(hi, entry.depth);
        }
    }
    result
}

fn clean_toc_label(text: &str) -> String {
    let first_line = text.lines().next().unwrap_or(text).trim();
    // Strip trailing dotted leader and page number ("1.2 Overview ...... 14" -> "1.2 Overview").
    let trimmed = first_line
        .trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace())
        .trim_end_matches(|c: char| ".·…‥ ".contains(c));
    if trimmed.len() >= 3 {
        trimmed.to_owned()
    } else {
        first_line.to_owned()
    }
}

// -----------------------------------------------------------------------------
// Column-relative geometry, visual style, and running-head witnesses
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct StyleKey {
    size_bucket: usize,
    not_centered: bool,
    not_caps: bool,
    not_bold: bool,
    italic: bool,
    not_underlined: bool,
}

fn is_all_caps(text: &str) -> bool {
    let mut count = 0usize;
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        if !c.is_uppercase() {
            return false;
        }
        count += 1;
    }
    // >= 4 alphabetic chars: "SCOPE", "LOSSES", "LIMITS", "NOTES" are true ALL-CAPS;
    // only 1-3 letter acronyms ("FAQ", "API") are excluded from forcing a separate caps tier.
    count >= 4
}

fn covered_span(element: &Element, pred: impl Fn(&super::Span) -> bool) -> bool {
    let len = element.text.trim().len();
    if len == 0 {
        return false;
    }
    let marked: u32 = element
        .spans
        .iter()
        .filter(|s| pred(s))
        .map(|s| s.end.saturating_sub(s.start))
        .sum();
    marked as usize * 10 >= len * 8
}

/// Detect 1..=4 column left margins on each page from body element `bbox.x` clusters.
fn compute_column_geometry(
    input: &DocumentInput,
    elements: &[Element],
) -> HashMap<u32, (Vec<f32>, f32)> {
    let mut by_page: HashMap<u32, Vec<(f32, f32)>> = HashMap::new();
    let widths: HashMap<u32, f32> = input.pages.iter().map(|p| (p.number, p.width)).collect();
    for e in elements {
        if matches!(e.role, Role::Paragraph | Role::ListItem | Role::Heading)
            && !e.role.furniture()
            && e.bbox.w > 0.0
        {
            by_page
                .entry(e.page)
                .or_default()
                .push((e.bbox.x, e.bbox.w));
        }
    }
    let mut out = HashMap::new();
    for (page, xs) in by_page {
        let w = widths.get(&page).copied().unwrap_or(612.0).max(1.0);
        let mut sorted: Vec<(f32, f32)> = xs;
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Cluster x coordinates within 12pt; keep clusters with enough support that
        // are separated from the previous column by at least 16% of page width.
        let mut clusters: Vec<(f32, usize, f32)> = Vec::new(); // (min_x, count, median_w_sum)
        for &(x, ew) in &sorted {
            if let Some(last) = clusters.last_mut()
                && x - last.0 <= 12.0
            {
                last.1 += 1;
                last.2 += ew;
            } else {
                clusters.push((x, 1, ew));
            }
        }
        let min_support = if sorted.len() >= 12 { 3 } else { 2 };
        let min_gap = w * 0.16;
        let mut cols: Vec<f32> = Vec::new();
        for &(cx, count, sum_w) in &clusters {
            if count < min_support {
                continue;
            }
            let avg_w = sum_w / count as f32;
            // A real multi-column band does not span >65% of the page width on average.
            if !cols.is_empty() && avg_w > w * 0.65 {
                continue;
            }
            if cols.last().is_none_or(|&prev| cx - prev >= min_gap) {
                cols.push(cx);
            }
        }
        if cols.is_empty() {
            let min_x = sorted.first().map_or(0.0, |p| p.0);
            cols.push(min_x);
        }
        // Only keep multiple columns when the first column's elements are narrow enough to be a column.
        if cols.len() >= 2 {
            let col0_max_x = cols[1] - 4.0;
            let wide_spanning = sorted
                .iter()
                .filter(|&&(x, ew)| x < col0_max_x && x + ew > cols[1] + 24.0)
                .count();
            if wide_spanning * 3 > sorted.len() {
                cols.truncate(1);
            }
        }
        out.insert(page, (cols, w));
    }
    out
}

fn column_index_for(x: f32, cols: &[f32]) -> usize {
    if cols.len() <= 1 {
        return 0;
    }
    let mut best = 0usize;
    for (idx, &cx) in cols.iter().enumerate() {
        if x >= cx - 10.0 {
            best = idx;
        }
    }
    best
}

fn rel_indent_and_center(e: &Element, page_geom: &HashMap<u32, (Vec<f32>, f32)>) -> (f32, bool) {
    let Some((cols, width)) = page_geom.get(&e.page) else {
        return (0.0, false);
    };
    let col_idx = column_index_for(e.bbox.x, cols);
    let col_left = cols.get(col_idx).copied().unwrap_or(0.0);
    let col_w = if let Some(&next_col) = cols.get(col_idx + 1) {
        (next_col - col_left).max(1.0)
    } else if cols.len() > 1 {
        (width - col_left).max(1.0)
    } else {
        (width - 2.0 * col_left).max(1.0)
    };
    let rel_x = (e.bbox.x - col_left).max(0.0);
    let col_cx = col_left + col_w * 0.5;
    let page_cx = width * 0.5;
    let centered = e.bbox.w < col_w * 0.78
        && ((e.bbox.cx() - col_cx).abs() < col_w * 0.08
            || (cols.len() == 1 && (e.bbox.cx() - page_cx).abs() < width * 0.06));
    (rel_x, centered)
}

fn indent_tier(rel_x: f32) -> u8 {
    if rel_x < 7.0 {
        0
    } else if rel_x < 22.0 {
        1
    } else if rel_x < 38.0 {
        2
    } else if rel_x < 56.0 {
        3
    } else {
        4
    }
}

fn collect_running_headers(elements: &[Element]) -> HashSet<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for e in elements.iter().filter(|e| e.role == Role::Header) {
        let stripped = e
            .text
            .trim()
            .trim_matches(|c: char| c.is_ascii_digit() || c.is_whitespace() || "|•—–-".contains(c));
        let k = norm_key(stripped);
        if k.len() >= 5 {
            *counts.entry(k).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .filter(|(_, n)| *n >= 2)
        .map(|(k, _)| k)
        .collect()
}

// -----------------------------------------------------------------------------
// Document-learned counter nesting order
// -----------------------------------------------------------------------------

fn learn_counter_order(
    markers: &[Option<MarkerKind>],
    indents: &[u8],
    sizes: &[f32],
) -> HashMap<(CounterFamily, CounterFamily), i32> {
    let mut votes: HashMap<(CounterFamily, CounterFamily), i32> = HashMap::new();
    for w in 0..markers.len().saturating_sub(1) {
        let (
            Some(MarkerKind::Counter { family: f_prev, .. }),
            Some(MarkerKind::Counter {
                family: f_cur,
                value: v_cur,
                ..
            }),
        ) = (&markers[w], &markers[w + 1])
        else {
            continue;
        };
        if f_prev == f_cur {
            continue;
        }
        // A counter restarting at 1 immediately after another counter strongly votes prev > cur.
        if *v_cur == 1 {
            let mut weight = 3;
            if indents[w + 1] > indents[w] {
                weight += 2;
            }
            if sizes[w + 1] <= sizes[w] + 0.5 {
                weight += 1;
            }
            *votes.entry((*f_prev, *f_cur)).or_default() += weight;
            *votes.entry((*f_cur, *f_prev)).or_default() -= weight;
        }
    }
    votes
}

fn default_counter_priority(f: CounterFamily) -> u8 {
    match f {
        CounterFamily::RomanUpper => 0,
        CounterFamily::AlphaUpper => 1,
        CounterFamily::ArabicDot | CounterFamily::ArabicBare => 2,
        CounterFamily::AlphaLower => 3,
        CounterFamily::RomanLower => 4,
        CounterFamily::ParenArabic => 5,
        CounterFamily::ParenAlphaUpper => 6,
        CounterFamily::ParenAlphaLower => 7,
        CounterFamily::ParenRomanLower => 8,
    }
}

fn counter_outranks(
    parent_f: CounterFamily,
    child_f: CounterFamily,
    votes: &HashMap<(CounterFamily, CounterFamily), i32>,
) -> std::cmp::Ordering {
    if parent_f == child_f {
        return std::cmp::Ordering::Equal;
    }
    if let Some(&v) = votes.get(&(parent_f, child_f)) {
        if v > 0 {
            return std::cmp::Ordering::Less; // parent_f is higher (smaller rank) than child_f
        } else if v < 0 {
            return std::cmp::Ordering::Greater;
        }
    }
    default_counter_priority(parent_f).cmp(&default_counter_priority(child_f))
}

// -----------------------------------------------------------------------------
// Main solver
// -----------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct HeadingInfo {
    elem_idx: Option<usize>,
    element_id: String,
    title: String,
    order: u32,
    page: u32,
    is_title: bool,
    declared_level: Option<u8>,
    missing_from_text: bool,
    outline_idx: Option<usize>,
    marker: Option<MarkerKind>,
    style_key: StyleKey,
    style_rank: usize,
    font_size: f32,
    rel_x: f32,
    indent: u8,
    centered: bool,
    toc_depth: Option<u8>,
    in_running_header: bool,
    front_matter: bool,
    is_attachment: bool,
}

fn is_decimal_parent_of(parent: &[u16], child: &[u16]) -> bool {
    child.len() == parent.len() + 1 && child.starts_with(parent)
}

fn is_decimal_ancestor_of(parent: &[u16], child: &[u16]) -> bool {
    child.len() > parent.len() && child.starts_with(parent)
}

fn marker_path(m: &Option<MarkerKind>) -> Option<Vec<u16>> {
    match m {
        Some(MarkerKind::DecimalPath(p)) => Some(p.clone()),
        Some(MarkerKind::Counter {
            family: CounterFamily::ArabicDot | CounterFamily::ArabicBare,
            value,
            ..
        }) => Some(vec![*value as u16]),
        Some(MarkerKind::Macro { sub_path, .. }) if !sub_path.is_empty() => Some(sub_path.clone()),
        _ => None,
    }
}

fn same_sibling_sequence(prev: &MarkerKind, cur: &MarkerKind) -> Option<i32> {
    match (prev, cur) {
        (MarkerKind::DecimalPath(a), MarkerKind::DecimalPath(b)) => {
            if a.len() == b.len() && a[..a.len() - 1] == b[..b.len() - 1] {
                let da = *a.last().unwrap();
                let db = *b.last().unwrap();
                if db == da + 1 {
                    return Some(60);
                } else if db > da {
                    return Some(40);
                }
            }
            None
        }
        (MarkerKind::AlphaDecimalPath(ca, a), MarkerKind::AlphaDecimalPath(cb, b)) => {
            if ca == cb && a.len() == b.len() && a[..a.len() - 1] == b[..b.len() - 1] {
                let da = *a.last().unwrap();
                let db = *b.last().unwrap();
                if db == da + 1 {
                    return Some(60);
                } else if db > da {
                    return Some(40);
                }
            }
            None
        }
        (
            MarkerKind::Counter {
                family: fa,
                value: va,
                ..
            },
            MarkerKind::Counter {
                family: fb,
                value: vb,
                ..
            },
        ) if fa == fb => {
            if *vb == *va + 1 {
                Some(58)
            } else if *vb > *va && *vb <= *va + 6 {
                Some(38)
            } else {
                None
            }
        }
        (
            MarkerKind::Macro {
                kind: ka,
                word: wa,
                value: va,
                ..
            },
            MarkerKind::Macro {
                kind: kb,
                word: wb,
                value: vb,
                ..
            },
        ) if ka == kb && wa == wb => match (va, vb) {
            (Some(a), Some(b)) if *b == *a + 1 => Some(62),
            (Some(a), Some(b)) if *b > *a => Some(46),
            _ => Some(40),
        },
        _ => None,
    }
}

/// Merge split multi-line display headings (e.g., `"Part One."` + `"The Income Tax Return"`,
/// `"7."` + `"Social Security..."`, `"1. Filing and Paying"` + `"Business Taxes"`, or
/// `"Do I Have To"` + `"File a Return?"`) while keeping exact native word and character
/// accounting intact.
pub(super) fn merge_split_headings(
    elements: &mut Vec<Element>,
    flows: &mut Vec<(u32, u32)>,
    title_index: &mut Option<usize>,
) {
    if elements.len() < 2 {
        return;
    }
    let standalone = |text: &str| -> bool {
        let low = text.trim().trim_end_matches(':').to_ascii_lowercase();
        matches!(
            low.as_str(),
            "abstract"
                | "introduction"
                | "contents"
                | "table of contents"
                | "overview"
                | "summary"
                | "reminders"
                | "what's new"
                | "what’s new"
                | "references"
                | "bibliography"
                | "index"
                | "glossary"
                | "preface"
                | "foreword"
                | "agreement"
                | "definitions"
                | "exclusions"
                | "conditions"
                | "scope"
                | "purpose"
                | "background"
                | "appendix"
                | "notes"
                | "future developments"
                | "useful items"
                | "additional information"
        ) || low.starts_with("what's new")
            || low.starts_with("what’s new")
    };
    let is_dangling = |text: &str| -> bool {
        let trimmed = text.trim_end();
        if trimmed.ends_with([',', '-', '–', '—', ':']) {
            return true;
        }
        let last = trimmed
            .split_whitespace()
            .next_back()
            .unwrap_or("")
            .to_ascii_lowercase();
        matches!(
            last.as_str(),
            "to" | "of"
                | "and"
                | "or"
                | "for"
                | "the"
                | "a"
                | "an"
                | "in"
                | "on"
                | "with"
                | "by"
                | "from"
                | "as"
                | "at"
        )
    };
    let is_bare_prefix = |text: &str| -> bool {
        let t = text.trim();
        if parse_marker(t).is_some() && strip_leading_marker(t).trim().is_empty() {
            return true;
        }
        if let Some(num) = t.strip_suffix('.')
            && !num.is_empty()
            && num.len() <= 3
            && num.bytes().all(|b| b.is_ascii_digit())
            && !num.starts_with('0')
        {
            return true;
        }
        false
    };

    // Median body paragraph font size so bare-prefix merge only absorbs wrapped
    // display titles (e.g., 18pt bold "7." + "Social Security...") and never swallows
    // ordinary body-sized paragraphs.
    let mut para_sizes: Vec<f32> = elements
        .iter()
        .filter(|e| e.role == Role::Paragraph && e.font_size > 0.0)
        .map(|e| e.font_size)
        .collect();
    para_sizes.sort_by(f32::total_cmp);
    let body_fs = if para_sizes.is_empty() {
        10.0
    } else {
        para_sizes[para_sizes.len() / 2]
    };

    let mut i = 0usize;
    while i + 1 < elements.len() {
        let can_merge = {
            let a = &elements[i];
            let b = &elements[i + 1];
            let a_trim = a.text.trim();
            let bare_a = a.role == Role::Heading && is_bare_prefix(a_trim);
            let b_ok_role = b.role == Role::Heading
                || (bare_a
                    && b.role == Role::Paragraph
                    && a.font_size >= (body_fs * 1.45).max(14.0)
                    && (b.font_size - a.font_size).abs() <= 1.2
                    && b.bold == a.bold
                    && b.text.split_whitespace().count() <= 16
                    && !b.text.trim().ends_with('.'));
            let both_declared =
                a.evidence == Evidence::Declared && b.evidence == Evidence::Declared;
            let same_page = a.page == b.page
                && a.role == Role::Heading
                && b_ok_role
                && !both_declared
                && a.origin == b.origin
                && a.cells.is_empty()
                && b.cells.is_empty();
            if !same_page {
                false
            } else {
                let b_trim = b.text.trim();
                let b_clean = parse_marker(b_trim).is_none()
                    && !standalone(b_trim)
                    && !b_trim.is_empty()
                    && a_trim.len() + b_trim.len() <= 180;
                let max_fs = a.font_size.max(b.font_size).max(8.0);
                let vgap = b.bbox.y - a.bbox.bottom();
                let aligned = (a.bbox.x - b.bbox.x).abs() <= 16.0
                    || (a.bbox.cx() - b.bbox.cx()).abs() <= 24.0;
                let stacked = b.bbox.y >= a.bbox.y - 2.0 && vgap <= 3.6 * max_fs;
                let same_line_pair = (a.bbox.cy() - b.bbox.cy()).abs() <= max_fs * 0.7
                    && b.bbox.x >= a.bbox.right() - 4.0
                    && b.bbox.x - a.bbox.right() <= max_fs * 3.0;
                if !b_clean || !(aligned && stacked || same_line_pair) {
                    false
                } else if bare_a {
                    if b.role == Role::Paragraph {
                        b.font_size >= a.font_size * 0.65 && b.font_size <= a.font_size * 1.45
                    } else {
                        let is_part_or_book = matches!(
                            parse_marker(a_trim),
                            Some(MarkerKind::Macro {
                                kind: MacroKind::Book | MacroKind::Part,
                                ..
                            })
                        );
                        is_part_or_book
                            && (a.font_size - b.font_size).abs() <= 0.6
                            && a.bold == b.bold
                    }
                } else {
                    let same_style = (a.font_size - b.font_size).abs() <= 0.6
                        && a.bold == b.bold
                        && is_all_caps(a_trim) == is_all_caps(b_trim);
                    let not_ended = !a_trim.ends_with(['.', '?', '!']);
                    let a_has_marker = parse_marker(a_trim).is_some();
                    same_style && not_ended && (a_has_marker || is_dangling(a_trim))
                }
            }
        };

        if can_merge {
            let b = elements.remove(i + 1);
            flows.remove(i + 1);
            if let Some(ti) = title_index.as_mut()
                && *ti > i
            {
                *ti -= 1;
            }
            let a = &mut elements[i];
            if b.evidence == Evidence::Declared {
                a.evidence = Evidence::Declared;
                a.level = a.level.or(b.level);
            }
            let sep_offset = (a.text.len() + 1) as u32;
            a.text.push(' ');
            a.text.push_str(b.text.trim());
            a.bbox = a.bbox.union(&b.bbox);
            a.font_size = a.font_size.max(b.font_size);
            a.words.extend(b.words);
            for mut sp in b.spans {
                sp.start = sp.start.saturating_add(sep_offset);
                sp.end = sp.end.saturating_add(sep_offset);
                a.spans.push(sp);
            }
            // Keep `i` unchanged so 3-line wrapped display headings can also join cleanly.
        } else {
            i += 1;
        }
    }
}

/// Resolve the whole-document heading hierarchy, update `Element::level` consistently,
/// and return the read-only [`Hierarchy`] record with extents, provenance, and uncertainty.
pub(crate) fn resolve(
    input: &DocumentInput,
    elements: &mut [Element],
    title_index: Option<usize>,
) -> Hierarchy {
    let page_count = input.pages.len().max(1);
    let headings: Vec<usize> = (0..elements.len())
        .filter(|&i| matches!(elements[i].role, Role::Title | Role::Heading))
        .collect();
    if headings.is_empty() {
        return Hierarchy::default();
    }

    // 1. Parse and disambiguate structural markers across all headings.
    let mut markers: Vec<Option<MarkerKind>> = headings
        .iter()
        .map(|&ei| {
            if elements[ei].role == Role::Title {
                None
            } else {
                parse_marker(&elements[ei].text)
            }
        })
        .collect();
    resolve_markers(&mut markers);

    // 2. Measure column-relative indentation, centering, and running header echoes.
    let page_geom = compute_column_geometry(input, elements);
    let running_headers = collect_running_headers(elements);
    let toc_depths = extract_toc_witnesses(input, elements, &headings, &page_geom);

    // 3. Identify front-matter / cover-page non-recurring display lines (pages 1..=2 before
    //    the first body prose or first major section/ToC) so they never swallow chapters.
    let first_body_order = elements
        .iter()
        .find(|e| e.role == Role::Paragraph && e.text.split_whitespace().count() >= 25)
        .map(|e| e.order)
        .unwrap_or(u32::MAX);
    let mut size_page_spread: HashMap<i32, HashSet<u32>> = HashMap::new();
    for &ei in &headings {
        let bucket = (elements[ei].font_size * 2.0).round() as i32;
        size_page_spread
            .entry(bucket)
            .or_default()
            .insert(elements[ei].page);
    }

    // 4. Cluster font sizes (largest first, 4% native / 14% OCR tolerance).
    let mut size_samples: Vec<(f32, bool)> = headings
        .iter()
        .filter(|&&ei| elements[ei].role != Role::Title)
        .map(|&ei| (elements[ei].font_size, elements[ei].origin == Origin::Ocr))
        .collect();
    size_samples.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut size_tops: Vec<f32> = Vec::new();
    for (sz, scanned) in size_samples {
        let keep = if scanned { 0.86 } else { 0.96 };
        if size_tops
            .last()
            .is_none_or(|&top| sz < keep * top && top - sz > 0.6)
        {
            size_tops.push(sz);
        }
    }

    // 5. Build HeadingInfo array with clean StyleKey and StyleRank.
    let mut raw_styles: Vec<StyleKey> = Vec::with_capacity(headings.len());
    let mut rel_xs = Vec::with_capacity(headings.len());
    let mut indents = Vec::with_capacity(headings.len());
    let mut centered_flags = Vec::with_capacity(headings.len());
    let mut font_sizes = Vec::with_capacity(headings.len());

    for (hi, &ei) in headings.iter().enumerate() {
        let e = &elements[ei];
        let (rx, ctr) = rel_indent_and_center(e, &page_geom);
        let ind = indent_tier(rx);
        let sb = size_tops
            .iter()
            .rposition(|&top| e.font_size <= top + 0.01)
            .unwrap_or(0);
        let caps = is_all_caps(&e.text);
        let ital = covered_span(e, |s| s.italic);
        let under = covered_span(e, |s| s.underline);
        raw_styles.push(StyleKey {
            size_bucket: sb,
            not_centered: !ctr,
            not_caps: !caps,
            not_bold: !e.bold,
            italic: ital,
            not_underlined: !under,
        });
        rel_xs.push(rx);
        indents.push(ind);
        centered_flags.push(ctr);
        font_sizes.push(e.font_size);
        let _ = hi;
    }

    // Compress unique non-title StyleKeys into contiguous ranks 0, 1, 2, ...
    let mut unique_styles: Vec<StyleKey> = raw_styles
        .iter()
        .enumerate()
        .filter(|&(hi, _)| elements[headings[hi]].role != Role::Title)
        .map(|(_, &sk)| sk)
        .collect();
    unique_styles.sort();
    unique_styles.dedup();
    let style_to_rank: BTreeMap<StyleKey, usize> = unique_styles
        .into_iter()
        .enumerate()
        .map(|(r, sk)| (sk, r))
        .collect();

    let counter_votes = learn_counter_order(&markers, &indents, &font_sizes);

    let mut infos: Vec<HeadingInfo> = Vec::with_capacity(headings.len());
    for (hi, &ei) in headings.iter().enumerate() {
        let e = &elements[ei];
        let is_title = e.role == Role::Title || title_index == Some(ei);
        let declared_level =
            (e.evidence == Evidence::Declared).then_some(e.level.unwrap_or(1).clamp(1, 16));
        let marker = markers[hi].clone();
        let is_attachment = matches!(
            marker,
            Some(MarkerKind::Macro {
                kind: MacroKind::Attachment,
                ..
            })
        );
        let sb_key = (e.font_size * 2.0).round() as i32;
        let pages_with_size = size_page_spread.get(&sb_key).map_or(0, HashSet::len);
        let front_matter = !is_title
            && declared_level.is_none()
            && page_count >= 3
            && e.page <= 2
            && e.order < first_body_order
            && marker.is_none()
            && !toc_depths.contains_key(&hi)
            && pages_with_size <= 2
            && !matches!(
                norm_key(&e.text).as_str(),
                "contents"
                    | "tableofcontents"
                    | "abstract"
                    | "introduction"
                    | "preface"
                    | "foreword"
                    | "summary"
            );
        let nk = norm_key(&e.text);
        let in_running_header = nk.len() >= 5
            && (running_headers.contains(&nk)
                || running_headers
                    .iter()
                    .any(|rh| rh.contains(&nk) || nk.contains(rh)));

        infos.push(HeadingInfo {
            elem_idx: Some(ei),
            element_id: e.id.clone(),
            title: e.text.clone(),
            order: e.order,
            page: e.page,
            is_title,
            declared_level,
            missing_from_text: false,
            outline_idx: None,
            marker,
            style_key: raw_styles[hi],
            style_rank: *style_to_rank.get(&raw_styles[hi]).unwrap_or(&0),
            font_size: e.font_size,
            rel_x: rel_xs[hi],
            indent: indents[hi],
            centered: centered_flags[hi],
            toc_depth: toc_depths.get(&hi).copied(),
            in_running_header,
            front_matter,
            is_attachment,
        });
    }

    // Reconcile declared PDF bookmarks against matched headings so that an unmatched
    // bookmark ancestor (e.g. a bitmap/rasterized heading) is retained explicitly as an
    // UnmatchedBookmark node instead of silently re-parenting its descendants onto an
    // earlier sibling and leaking that sibling's governed extent.
    let declared_count = infos.iter().filter(|h| h.declared_level.is_some()).count();
    if !input.outline.is_empty() && declared_count >= 2 {
        let mut hi_claimed = vec![false; infos.len()];
        let mut outline_to_hi: Vec<Option<usize>> = vec![None; input.outline.len()];
        for (oi, item) in input.outline.iter().enumerate() {
            let want = norm_key(&item.title);
            if want.len() < 3 {
                continue;
            }
            let want_stripped = norm_key(strip_leading_marker(&item.title));
            let want_lvl = item.level.clamp(1, 16);
            let matched = infos.iter().enumerate().position(|(hi, info)| {
                if info.page != item.page {
                    return false;
                }
                if info.is_title && want_lvl == 1 {
                    let have = norm_key(&info.title);
                    return !have.is_empty()
                        && (have == want || have.contains(&want) || want.contains(&have));
                }
                if hi_claimed[hi] || info.declared_level != Some(want_lvl) {
                    return false;
                }
                let have = norm_key(&info.title);
                if have == want
                    || (have.len() >= 4
                        && have.len() * 10 >= want.len() * 6
                        && (want.ends_with(&have) || want.starts_with(&have)))
                    || (want.len() * 10 >= have.len() * 7 && have.ends_with(&want))
                {
                    return true;
                }
                let have_stripped = norm_key(strip_leading_marker(&info.title));
                want_stripped.len() >= 4
                    && !have_stripped.is_empty()
                    && (have_stripped == want_stripped
                        || (have_stripped.len() * 10 >= want_stripped.len() * 7
                            && want_stripped.starts_with(&have_stripped)))
            });
            if let Some(hi) = matched {
                if !infos[hi].is_title {
                    hi_claimed[hi] = true;
                    infos[hi].outline_idx = Some(oi);
                }
                outline_to_hi[oi] = Some(hi);
            }
        }

        // Build declared outline parent links directly from `input.outline`.
        let mut outline_parent: Vec<Option<usize>> = vec![None; input.outline.len()];
        let mut o_stack: Vec<usize> = Vec::new();
        for (oi, item) in input.outline.iter().enumerate() {
            let lvl = item.level.clamp(1, 16);
            while let Some(&top) = o_stack.last() {
                if input.outline[top].level.clamp(1, 16) >= lvl {
                    o_stack.pop();
                } else {
                    break;
                }
            }
            outline_parent[oi] = o_stack.last().copied();
            o_stack.push(oi);
        }

        // Mark unmatched bookmarks that are structurally required:
        // (a) any unmatched ancestor of a matched declared heading;
        // (b) an unmatched bookmark on a later page with a picture/unread raster region
        //     and no extracted heading element on that page.
        let mut needed = vec![false; input.outline.len()];
        for (oi, m) in outline_to_hi.iter().enumerate() {
            if m.is_some() {
                let mut cur = outline_parent[oi];
                let mut guard = 0;
                while let Some(anc) = cur {
                    if outline_to_hi[anc].is_none() {
                        needed[anc] = true;
                    }
                    cur = outline_parent[anc];
                    guard += 1;
                    if guard > 32 {
                        break;
                    }
                }
            }
        }
        let first_matched_page = outline_to_hi
            .iter()
            .enumerate()
            .filter_map(|(oi, m)| m.map(|_| input.outline[oi].page))
            .min();
        for (oi, item) in input.outline.iter().enumerate() {
            if outline_to_hi[oi].is_some() || needed[oi] {
                continue;
            }
            if first_matched_page.is_some_and(|fp| item.page > fp)
                && (1..=page_count as u32).contains(&item.page)
                && !item.title.trim().is_empty()
            {
                let page_has_heading = elements
                    .iter()
                    .any(|e| e.page == item.page && matches!(e.role, Role::Heading | Role::Title));
                let page_has_raster = elements
                    .iter()
                    .any(|e| e.page == item.page && e.role == Role::Picture)
                    || input
                        .pages
                        .get((item.page - 1) as usize)
                        .is_some_and(|p| !p.raster_regions.is_empty());
                if !page_has_heading && page_has_raster {
                    needed[oi] = true;
                }
            }
        }

        let mut synthetic: Vec<HeadingInfo> = Vec::new();
        for (oi, item) in input.outline.iter().enumerate() {
            if !needed[oi] || item.title.trim().is_empty() {
                continue;
            }
            let target_page = item.page.clamp(1, page_count as u32);
            let anchor_order = elements
                .iter()
                .find(|e| {
                    e.page == target_page
                        && !e.role.furniture()
                        && item.y.is_none_or(|y| e.bbox.bottom() >= y - 12.0)
                })
                .or_else(|| {
                    elements
                        .iter()
                        .find(|e| e.page == target_page && !e.role.furniture())
                })
                .or_else(|| elements.iter().find(|e| e.page >= target_page))
                .map_or(0, |e| e.order);

            let title = item.title.trim().to_owned();
            let marker = parse_marker(&title);
            let is_attachment = matches!(
                marker,
                Some(MarkerKind::Macro {
                    kind: MacroKind::Attachment,
                    ..
                })
            );
            synthetic.push(HeadingInfo {
                elem_idx: None,
                element_id: format!("outline-{oi}"),
                title,
                order: anchor_order,
                page: target_page,
                is_title: false,
                declared_level: Some(item.level.clamp(1, 16)),
                missing_from_text: true,
                outline_idx: Some(oi),
                marker,
                style_key: StyleKey {
                    size_bucket: 0,
                    not_centered: true,
                    not_caps: true,
                    not_bold: false,
                    italic: false,
                    not_underlined: true,
                },
                style_rank: 0,
                font_size: 0.0,
                rel_x: 0.0,
                indent: 0,
                centered: false,
                toc_depth: None,
                in_running_header: false,
                front_matter: false,
                is_attachment,
            });
        }
        if !synthetic.is_empty() {
            infos.extend(synthetic);
            infos.sort_by_key(|h| {
                (
                    h.page,
                    h.order,
                    !h.missing_from_text,
                    h.outline_idx.unwrap_or(usize::MAX),
                )
            });
        }
    }

    // Determine dominant top-level body style (most frequent among the top 2 recurring styles).
    let mut style_counts: HashMap<usize, usize> = HashMap::new();
    for info in &infos {
        if !info.is_title && !info.front_matter && !info.missing_from_text {
            *style_counts.entry(info.style_rank).or_default() += 1;
        }
    }
    let top_body_style = (0..unique_count(&style_counts))
        .find(|r| style_counts.get(r).copied().unwrap_or(0) >= 2)
        .unwrap_or(0);

    // Count declared bookmarks to know if the PDF carries an authoritative outline.
    let has_declared_outline = declared_count >= 3;

    // 6. Ordered-tree right-spine solver.
    let mut parent_of: Vec<Option<usize>> = vec![None; infos.len()];
    let mut source_of: Vec<HierarchySource> = vec![HierarchySource::Typography; infos.len()];
    let mut confidence_of: Vec<f32> = vec![1.0; infos.len()];
    let mut uncertain_of: Vec<bool> = vec![false; infos.len()];
    let mut reason_of: Vec<String> = vec![String::new(); infos.len()];
    let mut alts_of: Vec<Vec<ParentAlternative>> = vec![Vec::new(); infos.len()];

    // Active right spine: indices into `infos` from outermost to innermost.
    let mut spine: Vec<usize> = Vec::new();
    // Most recent direct child of `None` (root) or `Some(parent_hi)` within the active scope.
    let mut last_child: HashMap<Option<usize>, usize> = HashMap::new();
    // Current attachment boundary index on the spine (if inside an Exhibit/Appendix/Schedule).
    let mut active_attachment: Option<usize> = None;

    for i in 0..infos.len() {
        let cur = &infos[i];

        // Case A: Document Title — stands at root, does not enter section spine.
        if cur.is_title {
            parent_of[i] = None;
            source_of[i] = HierarchySource::DocumentTitle;
            confidence_of[i] = 0.98;
            reason_of[i] = "document cover title".into();
            continue;
        }

        // Case B: Non-recurring cover-page subtitle before body prose begins.
        if cur.front_matter {
            parent_of[i] = None;
            source_of[i] = HierarchySource::FrontMatter;
            confidence_of[i] = 0.85;
            reason_of[i] = "non-recurring cover/front-matter line".into();
            continue;
        }

        // Case C: Author-declared PDF bookmark with true tree depth (including unmatched
        // bookmark ancestors preserved explicitly to prevent silent re-parenting).
        if let Some(d_lvl) = cur.declared_level {
            if d_lvl == 1 {
                spine.clear();
            } else {
                while let Some(&top) = spine.last() {
                    let top_info = &infos[top];
                    if let Some(tl) = top_info.declared_level {
                        if tl >= d_lvl {
                            spine.pop();
                            continue;
                        }
                        break;
                    } else {
                        // An undeclared heading shouldn't stay above a declared heading unless
                        // it is strictly larger and an explicit macro division.
                        let macro_parent = matches!(
                            top_info.marker,
                            Some(MarkerKind::Macro {
                                kind: MacroKind::Book | MacroKind::Part | MacroKind::Chapter,
                                ..
                            })
                        ) && top_info.font_size >= cur.font_size;
                        if !macro_parent {
                            spine.pop();
                            continue;
                        }
                        break;
                    }
                }
            }
            let par = spine.last().copied();
            parent_of[i] = par;
            if cur.missing_from_text {
                source_of[i] = HierarchySource::UnmatchedBookmark;
                confidence_of[i] = 0.72;
                uncertain_of[i] = true;
                reason_of[i] = format!(
                    "declared PDF bookmark at depth {d_lvl} absent from extracted text (anchored at page {})",
                    cur.page
                );
            } else if let Some(p) = par
                && infos[p].missing_from_text
            {
                source_of[i] = HierarchySource::DeclaredBookmark;
                confidence_of[i] = 0.75;
                uncertain_of[i] = true;
                reason_of[i] = format!(
                    "declared PDF bookmark at depth {d_lvl} under unmatched bookmark '{}'",
                    infos[p].title
                );
            } else {
                source_of[i] = HierarchySource::DeclaredBookmark;
                confidence_of[i] = 0.99;
                reason_of[i] = format!("declared PDF bookmark at depth {d_lvl}");
            }
            if cur.is_attachment {
                active_attachment = Some(i);
            } else if d_lvl == 1 {
                active_attachment = None;
            }
            last_child.insert(par, i);
            spine.push(i);
            continue;
        }

        // Case D: General ordered-tree candidate-parent scoring along the right spine.
        let mut candidates: Vec<(Option<usize>, f32, HierarchySource, String)> = Vec::new();

        // Build candidate list: Root (None) + every node currently on `spine`.
        let mut cand_list: Vec<Option<usize>> = Vec::with_capacity(spine.len() + 1);
        cand_list.push(None);
        for &p in &spine {
            cand_list.push(Some(p));
        }

        // Check if an exact dotted prefix parent exists on the spine!
        let cur_dec_path = marker_path(&cur.marker);
        let exact_prefix_parent: Option<usize> = if let Some(ref cp) = cur_dec_path {
            if cp.len() >= 2 {
                spine.iter().rev().copied().find(|&p| {
                    marker_path(&infos[p].marker).is_some_and(|pp| is_decimal_parent_of(&pp, cp))
                })
            } else {
                None
            }
        } else if let Some(MarkerKind::AlphaDecimalPath(ch, ref parts)) = cur.marker {
            if parts.len() == 1 {
                spine
                    .iter()
                    .rev()
                    .copied()
                    .find(|&p| match &infos[p].marker {
                        Some(MarkerKind::Macro {
                            kind: MacroKind::Attachment,
                            letter: Some(l),
                            ..
                        }) => *l == ch,
                        Some(MarkerKind::Counter {
                            family: CounterFamily::AlphaUpper,
                            value,
                            ..
                        }) => (*value as u8 - 1 + b'A') as char == ch,
                        _ => false,
                    })
            } else {
                let prefix = &parts[..parts.len() - 1];
                spine.iter().rev().copied().find(|&p| {
                    matches!(&infos[p].marker, Some(MarkerKind::AlphaDecimalPath(l, pp)) if *l == ch && pp.as_slice() == prefix)
                })
            }
        } else {
            None
        };

        let spine_has_book_or_part = spine.iter().any(|&sp| {
            matches!(
                infos[sp].marker,
                Some(MarkerKind::Macro {
                    kind: MacroKind::Book | MacroKind::Part,
                    ..
                })
            )
        });
        let cur_is_chapter = matches!(
            cur.marker,
            Some(MarkerKind::Macro {
                kind: MacroKind::Chapter,
                ..
            })
        );

        struct ScoreAcc {
            score: f32,
            best_src: HierarchySource,
            best_weight: f32,
            reasons: Vec<&'static str>,
        }
        impl ScoreAcc {
            fn cue(&mut self, w: f32, src: HierarchySource, tag: &'static str) {
                self.score += w;
                if w.abs() > self.best_weight {
                    self.best_weight = w.abs();
                    self.best_src = src;
                }
                if w > 0.0 {
                    self.reasons.push(tag);
                }
            }
        }

        for cand in cand_list {
            let mut acc = ScoreAcc {
                score: 0.0,
                best_src: HierarchySource::Typography,
                best_weight: 0.0,
                reasons: Vec::new(),
            };

            // 1. Exact dotted/appendix prefix containment
            if let Some(ep) = exact_prefix_parent {
                if cand == Some(ep) {
                    acc.cue(95.0, HierarchySource::NumberedPath, "exact numbered prefix");
                } else {
                    acc.score -= 80.0;
                }
            } else if let Some(ref cp) = cur_dec_path
                && cp.len() >= 2
                && let Some(p) = cand
                && let Some(pp) = marker_path(&infos[p].marker)
            {
                if is_decimal_ancestor_of(&pp, cp) {
                    acc.cue(55.0, HierarchySource::NumberedPath, "numbered ancestor");
                } else if pp.len() >= cp.len() {
                    acc.score -= 60.0;
                }
            }

            // 2. Attachment scope boundary
            if cur.is_attachment {
                match cand {
                    None => acc.cue(
                        40.0,
                        HierarchySource::AttachmentBoundary,
                        "top-level attachment",
                    ),
                    Some(p)
                        if matches!(
                            infos[p].marker,
                            Some(MarkerKind::Macro {
                                kind: MacroKind::Book | MacroKind::Part,
                                ..
                            })
                        ) =>
                    {
                        acc.cue(
                            30.0,
                            HierarchySource::AttachmentBoundary,
                            "attachment under part",
                        );
                    }
                    Some(_) => acc.score -= 45.0,
                }
            } else if let Some(att) = active_attachment {
                // Inside an attachment, prefer staying inside the attachment subtree unless
                // `cur` is a macro-division (Part/Chapter/Book) that clearly exits the attachment.
                let exits_att = matches!(
                    cur.marker,
                    Some(MarkerKind::Macro {
                        kind: MacroKind::Book | MacroKind::Part | MacroKind::Chapter,
                        ..
                    })
                ) && cur.font_size >= infos[att].font_size - 0.5;
                if !exits_att {
                    let inside_att =
                        cand.is_some_and(|p| p == att || is_descendant_of(&parent_of, p, att));
                    if inside_att {
                        acc.score += 22.0;
                    } else {
                        acc.score -= 35.0;
                    }
                }
            }

            // 3. Sibling continuity with the previous direct child of `cand`
            let prev_sib = last_child.get(&cand).copied();
            if let Some(s) = prev_sib {
                let sib = &infos[s];
                // Never treat a pre-attachment sibling as continuous with an inside-attachment heading.
                let same_scope = active_attachment.is_none_or(|att| {
                    cand == Some(att) || (s >= att) == (i >= att) || cur.is_attachment
                });
                if same_scope {
                    if let (Some(sm), Some(cm)) = (&sib.marker, &cur.marker)
                        && let Some(bonus) = same_sibling_sequence(sm, cm)
                    {
                        acc.cue(
                            bonus as f32,
                            HierarchySource::SiblingSequence,
                            "consecutive sibling counter",
                        );
                    }
                    // Visual style sibling consistency (handles unnumbered siblings like SCOPE/LOSSES/LIMITS)
                    if sib.style_key == cur.style_key
                        && (sib.rel_x - cur.rel_x).abs() <= 8.0
                        && sib.centered == cur.centered
                    {
                        let same_marker_kind = match (&sib.marker, &cur.marker) {
                            (None, None) => true,
                            (
                                Some(MarkerKind::Counter { family: a, .. }),
                                Some(MarkerKind::Counter { family: b, .. }),
                            ) => a == b,
                            (
                                Some(MarkerKind::DecimalPath(a)),
                                Some(MarkerKind::DecimalPath(b)),
                            ) => a.len() == b.len(),
                            (
                                Some(MarkerKind::Macro { kind: a, .. }),
                                Some(MarkerKind::Macro { kind: b, .. }),
                            ) => a == b,
                            _ => false,
                        };
                        if same_marker_kind {
                            acc.cue(
                                28.0,
                                HierarchySource::Typography,
                                "matches sibling style & indent",
                            );
                        } else if sib.marker.is_none() || cur.marker.is_none() {
                            acc.score += 12.0;
                        }
                    } else if (sib.font_size - cur.font_size).abs() <= 0.6
                        && sib.style_key.not_bold == cur.style_key.not_bold
                        && sib.style_key.not_caps == cur.style_key.not_caps
                        && (sib.rel_x - cur.rel_x).abs() <= 8.0
                        && sib.marker.is_none()
                        && cur.marker.is_none()
                    {
                        acc.cue(
                            22.0,
                            HierarchySource::Typography,
                            "matches sibling typography",
                        );
                    }
                }
            }

            // 4. Printed Table of Contents witness
            if let Some(cd) = cur.toc_depth {
                match cand {
                    None => {
                        if cd == 1 {
                            let spine_has_larger = spine
                                .iter()
                                .any(|&sp| infos[sp].style_rank < cur.style_rank);
                            let w = if spine_has_larger { 18.0 } else { 44.0 };
                            acc.cue(w, HierarchySource::TableOfContents, "ToC depth 1");
                        } else {
                            acc.score -= 22.0;
                        }
                    }
                    Some(p) => {
                        if let Some(pd) = infos[p].toc_depth {
                            if pd + 1 == cd {
                                acc.cue(44.0, HierarchySource::TableOfContents, "ToC parent depth");
                            } else if pd < cd {
                                acc.score += 10.0;
                            } else {
                                acc.score -= 38.0;
                            }
                        }
                    }
                }
            }

            // 5. Parent-child compatibility with `cand` itself
            match cand {
                None => {
                    // Root candidacy
                    if cur.style_rank == top_body_style && cur.indent == 0 {
                        acc.cue(
                            20.0,
                            HierarchySource::Typography,
                            "top-level document style",
                        );
                    } else if cur.style_rank == 0 {
                        acc.score += 14.0;
                    }
                    if matches!(
                        cur.marker,
                        Some(MarkerKind::Macro {
                            kind: MacroKind::Book | MacroKind::Part,
                            ..
                        })
                    ) {
                        acc.cue(
                            30.0,
                            HierarchySource::MacroDivision,
                            "top-level macro division",
                        );
                    } else if cur_is_chapter && !spine_has_book_or_part {
                        acc.cue(
                            34.0,
                            HierarchySource::MacroDivision,
                            "top-level chapter division",
                        );
                    }
                    if cur.in_running_header {
                        acc.score += 12.0;
                    }
                    // Penalize root if a clear counter restart or indented child belongs under a parent
                    if cur.indent >= 1 && !spine.is_empty() {
                        acc.score -= 18.0;
                    }
                    if has_declared_outline && !spine.is_empty() {
                        // Undeclared minor subheadings inside a bookmarked doc should nest under active bookmark
                        let top_decl_sz = spine
                            .iter()
                            .filter_map(|&p| {
                                (!infos[p].missing_from_text && infos[p].declared_level.is_some())
                                    .then_some(infos[p].font_size)
                            })
                            .fold(f32::INFINITY, f32::min);
                        if cur.font_size < top_decl_sz * 0.96 {
                            acc.score -= 30.0;
                        }
                    }
                }
                Some(p) => {
                    let par = &infos[p];
                    let spine_pos = spine.iter().position(|&x| x == p).unwrap_or(0);
                    let is_spine_tip = spine_pos + 1 == spine.len();
                    let mut macro_overrides_size = false;

                    // A Chapter division should not nest under a non-Book/Part heading
                    // (e.g. a slightly larger front-matter heading like "Acknowledgements").
                    if cur_is_chapter
                        && !matches!(
                            par.marker,
                            Some(MarkerKind::Macro {
                                kind: MacroKind::Book | MacroKind::Part,
                                ..
                            })
                        )
                    {
                        acc.score -= 34.0;
                    }

                    // 5a. Macro-division ordering (Book > Part > Chapter > Article > Section)
                    if let (
                        Some(MarkerKind::Macro { kind: pk, .. }),
                        Some(MarkerKind::Macro { kind: ck, .. }),
                    ) = (&par.marker, &cur.marker)
                    {
                        if *pk == *ck {
                            acc.score -= 65.0;
                        } else if *pk < *ck && *ck != MacroKind::Attachment {
                            // Prefer the deepest macro ancestor on the spine that still outranks `ck`.
                            let deeper_macro = spine[spine_pos + 1..].iter().any(|&d| {
                                matches!(infos[d].marker, Some(MarkerKind::Macro { kind: dk, .. }) if dk < *ck)
                            });
                            if !deeper_macro {
                                acc.cue(
                                    38.0,
                                    HierarchySource::MacroDivision,
                                    "macro division hierarchy",
                                );
                                if par.font_size >= cur.font_size * 0.70 {
                                    macro_overrides_size = true;
                                }
                            }
                        } else if *pk > *ck {
                            acc.score -= 55.0;
                        }
                    } else if let Some(MarkerKind::Macro { kind: pk, .. }) = par.marker {
                        let cur_is_chapter_counter = matches!(
                            cur.marker,
                            Some(MarkerKind::Counter {
                                family: CounterFamily::ArabicDot | CounterFamily::ArabicBare,
                                ..
                            })
                        );
                        let part_over_chapter = matches!(pk, MacroKind::Book | MacroKind::Part)
                            && cur_is_chapter_counter;
                        let direct_macro_child = matches!(
                            pk,
                            MacroKind::Book
                                | MacroKind::Part
                                | MacroKind::Chapter
                                | MacroKind::Article
                                | MacroKind::Section
                        ) && matches!(
                            cur.marker,
                            Some(MarkerKind::Counter { .. } | MarkerKind::DecimalPath(_)) | None
                        ) && is_spine_tip;

                        if part_over_chapter && par.font_size >= cur.font_size * 0.70 {
                            // A Book/Part governs numbered chapters even when chapter display type
                            // is slightly larger (e.g., IRS Part One 17.5pt > Chapter 1 18pt).
                            acc.cue(38.0, HierarchySource::MacroDivision, "chapter under part");
                            macro_overrides_size = true;
                        } else if direct_macro_child && par.font_size >= cur.font_size * 0.85 {
                            acc.cue(24.0, HierarchySource::MacroDivision, "under macro division");
                        }
                    }

                    // 5b. Learned counter family nesting ("A." -> "1." -> "a." -> "(1)")
                    let mut counter_nests = false;
                    if let (
                        Some(MarkerKind::Counter { family: pf, .. }),
                        Some(MarkerKind::Counter {
                            family: cf,
                            value: cv,
                            ..
                        }),
                    ) = (&par.marker, &cur.marker)
                    {
                        match counter_outranks(*pf, *cf, &counter_votes) {
                            std::cmp::Ordering::Less => {
                                let deeper_counter = spine[spine_pos + 1..].iter().any(|&d| {
                                    matches!(
                                        infos[d].marker,
                                        Some(MarkerKind::Counter { family: df, .. })
                                            if counter_outranks(*pf, df, &counter_votes) == std::cmp::Ordering::Less
                                                && counter_outranks(df, *cf, &counter_votes) == std::cmp::Ordering::Less
                                    )
                                });
                                if !deeper_counter {
                                    let bonus = if *cv == 1 { 38.0 } else { 28.0 };
                                    acc.cue(
                                        bonus,
                                        HierarchySource::SiblingSequence,
                                        "subordinate counter family",
                                    );
                                    counter_nests = true;
                                }
                            }
                            std::cmp::Ordering::Equal => {
                                acc.score -= 55.0;
                            }
                            std::cmp::Ordering::Greater => {
                                acc.score -= 50.0;
                            }
                        }
                    }

                    // 5c. Typography prominence (parent more prominent than child)
                    if par.style_rank < cur.style_rank {
                        // Prefer the nearest (deepest) visually larger parent over jumping past intermediate levels
                        let rank_gap = (cur.style_rank - par.style_rank) as f32;
                        let bonus = (22.0 - 2.0 * (rank_gap - 1.0)).max(8.0);
                        acc.cue(bonus, HierarchySource::Typography, "subordinate typography");
                    } else if par.style_rank == cur.style_rank {
                        // Equal typography only nests if indentation, counter nesting, or macro overrides!
                        if cur.indent <= par.indent && !macro_overrides_size && !counter_nests {
                            acc.score -= 26.0;
                        }
                    } else if !macro_overrides_size {
                        // Visually inverted (child larger than parent): penalize unless macro/numbering overrides
                        acc.score -= 36.0;
                    }

                    // 5d. Column-relative indentation
                    if cur.rel_x >= par.rel_x + 7.0 && !cur.centered {
                        acc.cue(22.0, HierarchySource::Indentation, "indented under parent");
                    } else if par.centered && !cur.centered {
                        acc.cue(
                            16.0,
                            HierarchySource::Indentation,
                            "left-aligned under centered heading",
                        );
                    } else if cur.rel_x + 7.0 < par.rel_x && !par.centered {
                        acc.score -= 32.0;
                    }

                    // 5e. Recency tie-breaker (prefer closer parent on equal evidence)
                    let spine_pos = spine.iter().position(|&x| x == p).unwrap_or(0) as f32;
                    acc.score += spine_pos * 0.5;
                }
            }

            let reason = if acc.reasons.is_empty() {
                if cand.is_none() {
                    "top-level section".into()
                } else {
                    "nearest compatible ancestor".into()
                }
            } else {
                acc.reasons.dedup();
                acc.reasons.join(", ")
            };
            candidates.push((cand, acc.score, acc.best_src, reason));
        }

        candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (best_cand, best_score, best_src, best_reason) = candidates[0].clone();
        let margin = if candidates.len() >= 2 {
            best_score - candidates[1].1
        } else {
            40.0
        };
        let conf = (1.0 / (1.0 + (-margin / 12.0).exp())).clamp(0.5, 0.99);
        let uncertain = candidates.len() >= 2 && margin < 12.0;

        let mut alts = Vec::new();
        if uncertain {
            for (alt_cand, alt_score, _, alt_reason) in candidates.iter().skip(1).take(2) {
                if best_score - alt_score < 18.0 {
                    alts.push(ParentAlternative {
                        parent_order: alt_cand.map(|p| infos[p].order),
                        parent_id: alt_cand.map(|p| infos[p].element_id.clone()),
                        score: (*alt_score * 10.0).round() / 10.0,
                        reason: alt_reason.clone(),
                    });
                }
            }
        }

        parent_of[i] = best_cand;
        source_of[i] = best_src;
        confidence_of[i] = (conf * 1000.0).round() / 1000.0;
        uncertain_of[i] = uncertain;
        reason_of[i] = best_reason;
        alts_of[i] = alts;

        // Update right spine: truncate after `best_cand`, then push `i`.
        match best_cand {
            None => {
                spine.clear();
                if cur.is_attachment {
                    active_attachment = Some(i);
                } else {
                    active_attachment = None;
                }
            }
            Some(p) => {
                if let Some(pos) = spine.iter().position(|&x| x == p) {
                    spine.truncate(pos + 1);
                }
                if cur.is_attachment {
                    active_attachment = Some(i);
                } else if let Some(att) = active_attachment
                    && !spine.contains(&att)
                {
                    active_attachment = None;
                }
            }
        }
        last_child.insert(best_cand, i);
        spine.push(i);
    }

    // 7. Compute true 1-based depths, ancestor chains, and governed passage extents.
    let mut depths: Vec<u8> = vec![1; infos.len()];
    let mut ancestors: Vec<Vec<u32>> = vec![Vec::new(); infos.len()];
    for i in 0..infos.len() {
        if infos[i].is_title {
            depths[i] = 0;
            continue;
        }
        if let Some(p) = parent_of[i] {
            depths[i] = depths[p].saturating_add(1);
            let mut chain = ancestors[p].clone();
            chain.push(infos[p].order);
            ancestors[i] = chain;
        } else {
            depths[i] = 1;
        }
    }

    let max_body_order = elements.last().map_or(0, |e| e.order);
    let max_body_page = elements.last().map_or(1, |e| e.page);

    // Governed span for heading i ends just before the next non-front-matter heading j
    // whose depth <= depths[i] (or end of document).
    let mut end_orders: Vec<u32> = vec![max_body_order; infos.len()];
    let mut end_pages: Vec<u32> = vec![max_body_page; infos.len()];
    for i in 0..infos.len() {
        if infos[i].is_title || infos[i].front_matter {
            end_orders[i] = infos[i].order;
            end_pages[i] = infos[i].page;
            continue;
        }
        for j in i + 1..infos.len() {
            if infos[j].is_title || infos[j].front_matter {
                continue;
            }
            if depths[j] <= depths[i] {
                let prev_order = infos[j].order.saturating_sub(1).max(infos[i].order);
                end_orders[i] = prev_order;
                // Find the page of the last body element <= prev_order.
                let last_el = elements
                    .iter()
                    .rev()
                    .find(|e| e.order <= prev_order && !e.role.furniture());
                end_pages[i] = last_el.map_or(infos[i].page, |e| e.page).max(infos[i].page);
                break;
            }
        }
    }

    // 8. Project tree depths onto `Element::level` (1..=6) without unnecessary L6 clipping.
    let has_title = infos.iter().any(|h| h.is_title);
    let max_depth = depths.iter().copied().max().unwrap_or(1);
    let shift = u8::from(has_title && max_depth <= 5);

    let mut nodes = Vec::with_capacity(infos.len());
    let mut title_order = None;

    for i in 0..infos.len() {
        let info = &infos[i];
        if let Some(ei) = info.elem_idx {
            if info.is_title {
                title_order = Some(info.order);
                elements[ei].level = None;
            } else if info.front_matter {
                elements[ei].level = Some((1 + shift).min(6));
            } else if let Some(dl) = info.declared_level {
                // Preserve true declared depth (capped at 6 for Markdown; full depth stays in HierarchyNode).
                elements[ei].level = Some(dl.clamp(1, 6));
            } else {
                elements[ei].level = Some((depths[i] + shift).clamp(1, 6));
            }
        }

        let parent_order = parent_of[i].map(|p| infos[p].order);
        let parent_id = parent_of[i].map(|p| infos[p].element_id.clone());
        let parent_distance_pages =
            parent_of[i].map_or(0, |p| info.page.saturating_sub(infos[p].page));

        nodes.push(HierarchyNode {
            order: info.order,
            element_id: info.element_id.clone(),
            page: info.page,
            title: info.title.clone(),
            depth: if info.is_title { 0 } else { depths[i] },
            parent_order,
            parent_id,
            ancestor_orders: ancestors[i].clone(),
            parent_distance_pages,
            start_order: info.order,
            end_order: end_orders[i],
            start_page: info.page,
            end_page: end_pages[i],
            source: source_of[i],
            confidence: confidence_of[i],
            uncertain: uncertain_of[i],
            missing_from_text: info.missing_from_text,
            projected_level: None,
            reason: reason_of[i].clone(),
            alternatives: alts_of[i].clone(),
        });
    }

    Hierarchy { title_order, nodes }
}

fn is_descendant_of(parent_of: &[Option<usize>], mut node: usize, anc: usize) -> bool {
    let mut steps = 0;
    while let Some(p) = parent_of[node] {
        if p == anc {
            return true;
        }
        node = p;
        steps += 1;
        if steps > 32 {
            break;
        }
    }
    false
}

fn unique_count(counts: &HashMap<usize, usize>) -> usize {
    counts.keys().copied().max().map_or(0, |m| m + 1)
}

/// Record each heading's projected block level on `hierarchy` right after Studio
/// projection so subsequent live reconciliations can distinguish deliberate user
/// level edits from untouched deep headings clamped to Markdown's 6-level cap.
pub(crate) fn stamp_projected_levels(hierarchy: &mut Hierarchy, elements: &[Element]) {
    let by_id: HashMap<&str, &Element> = elements.iter().map(|e| (e.id.as_str(), e)).collect();
    for node in &mut hierarchy.nodes {
        if let Some(e) = by_id.get(node.element_id.as_str()) {
            node.projected_level = e.level;
        }
    }
}

/// Reconcile a live slice of Studio visible [`Element`]s against the parser's
/// reconstructed [`Hierarchy`], preserving uncapped tree depths (`depth > 6`),
/// uncertainty/confidence/alternatives, and `UnmatchedBookmark` virtual ancestors
/// through clean projection and unrelated edits, while immediately re-parenting
/// and recomputing extents on deliberate structural edits.
pub(crate) fn reconcile_live(
    base: Option<&Hierarchy>,
    elements: &[Element],
    edited_ids: &HashSet<String>,
) -> Hierarchy {
    let last_body = elements.iter().rev().find(|e| !e.role.furniture());
    let doc_end_order = last_body.map_or(0, |e| e.order);
    let doc_end_page = last_body.map_or(1, |e| e.page);

    let base_by_id: HashMap<&str, &HierarchyNode> = base
        .into_iter()
        .flat_map(|h| h.nodes.iter())
        .map(|n| (n.element_id.as_str(), n))
        .collect();

    let live_order_by_id: HashMap<&str, u32> =
        elements.iter().map(|e| (e.id.as_str(), e.order)).collect();

    enum LiveItem<'a> {
        Element(&'a Element),
        Virtual(&'a HierarchyNode, u32),
    }

    let heading_elems: Vec<&Element> = elements
        .iter()
        .filter(|e| matches!(e.role, Role::Title | Role::Heading))
        .collect();

    // Retain virtual UnmatchedBookmark nodes unless their page lost all content or a
    // real heading matching their title now exists on that page (e.g. via OCR or edit).
    let mut virtuals: Vec<(&HierarchyNode, u32)> = Vec::new();
    if let Some(bh) = base {
        for n in &bh.nodes {
            if !n.missing_from_text {
                continue;
            }
            let want = norm_key(&n.title);
            let now_present = heading_elems.iter().any(|e| {
                e.page == n.page && {
                    let have = norm_key(&e.text);
                    !want.is_empty()
                        && (have == want || have.contains(&want) || want.contains(&have))
                }
            });
            if now_present {
                continue;
            }
            let anchor = elements
                .iter()
                .find(|e| e.page == n.page && !e.role.furniture())
                .or_else(|| {
                    elements
                        .iter()
                        .find(|e| e.page >= n.page && !e.role.furniture())
                });
            if let Some(anc) = anchor {
                virtuals.push((n, anc.order));
            }
        }
    }

    if heading_elems.is_empty() && virtuals.is_empty() {
        return Hierarchy::default();
    }

    // Merge real headings (in exact live reading order) with active virtual bookmarks.
    let mut items: Vec<LiveItem<'_>> = Vec::with_capacity(heading_elems.len() + virtuals.len());
    let mut v_idx = 0usize;
    for e in heading_elems {
        while v_idx < virtuals.len() {
            let (vn, v_ord) = virtuals[v_idx];
            if vn.page < e.page || (vn.page == e.page && v_ord <= e.order) {
                items.push(LiveItem::Virtual(vn, v_ord));
                v_idx += 1;
            } else {
                break;
            }
        }
        items.push(LiveItem::Element(e));
    }
    while v_idx < virtuals.len() {
        let (vn, v_ord) = virtuals[v_idx];
        items.push(LiveItem::Virtual(vn, v_ord));
        v_idx += 1;
    }

    let mut title_order: Option<u32> = None;
    let mut stack: Vec<(usize, u8)> = Vec::new(); // (node_idx, effective_depth)
    let mut nodes: Vec<HierarchyNode> = Vec::with_capacity(items.len());
    let mut is_front_matter: Vec<bool> = Vec::with_capacity(items.len());

    for item in items {
        match item {
            LiveItem::Virtual(vn, anchor_order) => {
                let eff_depth = vn.depth.max(1);
                while let Some(&(_, top_d)) = stack.last() {
                    if top_d >= eff_depth {
                        stack.pop();
                    } else {
                        break;
                    }
                }
                let parent_node = stack.last().map(|&(ni, _)| ni);
                let depth = parent_node.map_or(1, |ni| nodes[ni].depth.saturating_add(1));
                let parent_order = parent_node.map(|ni| nodes[ni].order);
                let parent_id = parent_node.map(|ni| nodes[ni].element_id.clone());
                let parent_distance_pages =
                    parent_node.map_or(0, |ni| vn.page.saturating_sub(nodes[ni].page));
                let ancestor_orders: Vec<u32> =
                    stack.iter().map(|&(ni, _)| nodes[ni].order).collect();
                let node_idx = nodes.len();
                nodes.push(HierarchyNode {
                    order: anchor_order,
                    element_id: vn.element_id.clone(),
                    page: vn.page,
                    title: vn.title.clone(),
                    depth,
                    parent_order,
                    parent_id,
                    ancestor_orders,
                    parent_distance_pages,
                    start_order: anchor_order,
                    end_order: doc_end_order,
                    start_page: vn.page,
                    end_page: doc_end_page,
                    source: HierarchySource::UnmatchedBookmark,
                    confidence: vn.confidence,
                    uncertain: true,
                    missing_from_text: true,
                    projected_level: None,
                    reason: vn.reason.clone(),
                    alternatives: Vec::new(),
                });
                is_front_matter.push(false);
                stack.push((node_idx, eff_depth));
            }
            LiveItem::Element(e) => {
                if e.role == Role::Title {
                    if title_order.is_none() {
                        title_order = Some(e.order);
                    }
                    let orig = base_by_id.get(e.id.as_str()).copied();
                    nodes.push(HierarchyNode {
                        order: e.order,
                        element_id: e.id.clone(),
                        page: e.page,
                        title: e.text.clone(),
                        depth: 0,
                        parent_order: None,
                        parent_id: None,
                        ancestor_orders: Vec::new(),
                        parent_distance_pages: 0,
                        start_order: e.order,
                        end_order: e.order,
                        start_page: e.page,
                        end_page: e.page,
                        source: orig.map_or(HierarchySource::DocumentTitle, |o| o.source),
                        confidence: orig.map_or(0.98, |o| o.confidence),
                        uncertain: false,
                        missing_from_text: false,
                        projected_level: e.level,
                        reason: orig.map_or_else(|| "document title".into(), |o| o.reason.clone()),
                        alternatives: Vec::new(),
                    });
                    is_front_matter.push(false);
                    continue;
                }

                let orig = base_by_id
                    .get(e.id.as_str())
                    .copied()
                    .filter(|o| o.depth > 0);
                let is_edited = edited_ids.contains(&e.id);
                let level_changed = if let Some(o) = orig {
                    if let Some(pl) = o.projected_level {
                        e.level != Some(pl)
                    } else {
                        is_edited && e.level.is_some_and(|l| l != o.depth.clamp(1, 6))
                    }
                } else {
                    false
                };

                // Preserve non-recurring front-matter headings untouched unless manually edited.
                if let Some(o) = orig
                    && o.source == HierarchySource::FrontMatter
                    && !level_changed
                {
                    nodes.push(HierarchyNode {
                        order: e.order,
                        element_id: e.id.clone(),
                        page: e.page,
                        title: e.text.clone(),
                        depth: 1,
                        parent_order: None,
                        parent_id: None,
                        ancestor_orders: Vec::new(),
                        parent_distance_pages: 0,
                        start_order: e.order,
                        end_order: e.order,
                        start_page: e.page,
                        end_page: e.page,
                        source: HierarchySource::FrontMatter,
                        confidence: o.confidence,
                        uncertain: o.uncertain,
                        missing_from_text: false,
                        projected_level: e.level,
                        reason: o.reason.clone(),
                        alternatives: Vec::new(),
                    });
                    is_front_matter.push(true);
                    continue;
                }

                let eff_depth = if let Some(o) = orig
                    && !level_changed
                {
                    o.depth.max(1)
                } else {
                    e.level.unwrap_or(1).max(1)
                };

                while let Some(&(_, top_d)) = stack.last() {
                    if top_d >= eff_depth {
                        stack.pop();
                    } else {
                        break;
                    }
                }

                let parent_node = stack.last().map(|&(ni, _)| ni);
                let parent_order = parent_node.map(|ni| nodes[ni].order);
                let parent_id = parent_node.map(|ni| nodes[ni].element_id.clone());
                let parent_distance_pages =
                    parent_node.map_or(0, |ni| e.page.saturating_sub(nodes[ni].page));
                let ancestor_orders: Vec<u32> =
                    stack.iter().map(|&(ni, _)| nodes[ni].order).collect();

                let same_parent_as_orig = orig.is_some_and(|o| o.parent_id == parent_id);
                let depth = if let Some(o) = orig
                    && !level_changed
                    && same_parent_as_orig
                {
                    o.depth.max(1)
                } else {
                    parent_node.map_or(1, |ni| nodes[ni].depth.saturating_add(1))
                };

                let (source, confidence, uncertain, reason, alternatives) = if level_changed {
                    (
                        HierarchySource::ManualEdit,
                        1.0,
                        false,
                        format!("manual Studio heading level {}", e.level.unwrap_or(1)),
                        Vec::new(),
                    )
                } else if let Some(o) = orig {
                    if same_parent_as_orig {
                        let remapped_alts: Vec<ParentAlternative> = o
                            .alternatives
                            .iter()
                            .filter_map(|alt| match alt.parent_id.as_deref() {
                                None => Some(alt.clone()),
                                Some(pid) => live_order_by_id.get(pid).copied().map(|ord| {
                                    let mut c = alt.clone();
                                    c.parent_order = Some(ord);
                                    c
                                }),
                            })
                            .collect();
                        (
                            o.source,
                            o.confidence,
                            o.uncertain,
                            o.reason.clone(),
                            remapped_alts,
                        )
                    } else {
                        (
                            o.source,
                            (o.confidence * 0.9).clamp(0.5, 0.95),
                            o.uncertain,
                            "re-parented after structural edit".into(),
                            Vec::new(),
                        )
                    }
                } else if is_edited {
                    (
                        HierarchySource::ManualEdit,
                        1.0,
                        false,
                        "manual Studio heading edit".into(),
                        Vec::new(),
                    )
                } else {
                    (
                        if e.evidence == Evidence::Declared {
                            HierarchySource::DeclaredBookmark
                        } else {
                            HierarchySource::Typography
                        },
                        0.9,
                        false,
                        "projected from calibrated block levels".into(),
                        Vec::new(),
                    )
                };

                let node_idx = nodes.len();
                nodes.push(HierarchyNode {
                    order: e.order,
                    element_id: e.id.clone(),
                    page: e.page,
                    title: e.text.clone(),
                    depth,
                    parent_order,
                    parent_id,
                    ancestor_orders,
                    parent_distance_pages,
                    start_order: e.order,
                    end_order: doc_end_order,
                    start_page: e.page,
                    end_page: doc_end_page,
                    source,
                    confidence,
                    uncertain,
                    missing_from_text: false,
                    projected_level: orig.and_then(|o| o.projected_level).or(e.level),
                    reason,
                    alternatives,
                });
                is_front_matter.push(false);
                stack.push((node_idx, eff_depth));
            }
        }
    }

    // Compute exact governed passage extents (start_order..=end_order, start_page..=end_page).
    for i in 0..nodes.len() {
        if nodes[i].depth == 0 || is_front_matter[i] {
            continue;
        }
        let my_depth = nodes[i].depth;
        let next_peer = (i + 1..nodes.len())
            .find(|&j| nodes[j].depth > 0 && !is_front_matter[j] && nodes[j].depth <= my_depth);
        if let Some(j) = next_peer {
            let peer_order = nodes[j].order;
            let end_el = elements.iter().rev().find(|e| {
                !e.role.furniture() && e.order < peer_order && e.order >= nodes[i].start_order
            });
            if let Some(end) = end_el {
                nodes[i].end_order = end.order;
                nodes[i].end_page = end.page.max(nodes[i].start_page);
            } else {
                nodes[i].end_order = nodes[i].start_order;
                nodes[i].end_page = nodes[i].start_page;
            }
        }
    }

    Hierarchy { title_order, nodes }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{PageInput, Rect};

    fn make_input(pages: u32) -> DocumentInput {
        DocumentInput {
            format: "pdf".into(),
            pages: (1..=pages)
                .map(|n| PageInput {
                    number: n,
                    width: 612.0,
                    height: 792.0,
                    ..Default::default()
                })
                .collect(),
            fonts: Vec::new(),
            outline: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn elem(
        id: &str,
        page: u32,
        order: u32,
        role: Role,
        text: &str,
        size: f32,
        bold: bool,
        x: f32,
        y: f32,
    ) -> Element {
        Element {
            id: id.to_owned(),
            page,
            role,
            text: text.to_owned(),
            bbox: Rect {
                x,
                y,
                w: 180.0,
                h: size,
            },
            image_asset: None,
            display: false,
            level: None,
            order,
            font_size: size,
            bold,
            spans: Vec::new(),
            cells: Vec::new(),
            rows: 0,
            cols: 0,
            continues: false,
            tight: false,
            stacked: false,
            origin: Origin::Native,
            evidence: Evidence::Layout,
            confidence: 1.0,
            words: Vec::new(),
        }
    }

    #[test]
    fn twin_exclusions_parent_distance_extents_and_attachment_reset() {
        let input = make_input(20);
        let mut elems = vec![
            elem(
                "h0",
                1,
                0,
                Role::Title,
                "COMMERCIAL PROPERTY POLICY",
                18.0,
                true,
                54.0,
                40.0,
            ),
            elem(
                "h1",
                1,
                1,
                Role::Heading,
                "A. COVERAGE",
                13.0,
                true,
                54.0,
                90.0,
            ),
            elem(
                "h2",
                1,
                2,
                Role::Heading,
                "1. Covered Buildings",
                11.0,
                true,
                72.0,
                120.0,
            ),
            elem(
                "p1",
                2,
                3,
                Role::Paragraph,
                "We cover buildings described in the declarations.",
                10.0,
                false,
                72.0,
                100.0,
            ),
            elem(
                "h3",
                6,
                4,
                Role::Heading,
                "B. EXCLUSIONS",
                13.0,
                true,
                54.0,
                90.0,
            ),
            elem(
                "h4",
                6,
                5,
                Role::Heading,
                "1. Governmental Action",
                11.0,
                true,
                72.0,
                120.0,
            ),
            elem(
                "h5",
                17,
                6,
                Role::Heading,
                "2. Earth Movement",
                11.0,
                true,
                72.0,
                120.0,
            ),
            elem(
                "p2",
                18,
                7,
                Role::Paragraph,
                "Earthquake and landslide are excluded.",
                10.0,
                false,
                72.0,
                150.0,
            ),
            elem(
                "h6",
                20,
                8,
                Role::Heading,
                "EXHIBIT A — ENDORSEMENTS",
                13.0,
                true,
                54.0,
                90.0,
            ),
            elem(
                "h7",
                20,
                9,
                Role::Heading,
                "1. Ordinance or Law",
                11.0,
                true,
                72.0,
                120.0,
            ),
            elem(
                "p3",
                20,
                10,
                Role::Paragraph,
                "This endorsement modifies coverage.",
                10.0,
                false,
                72.0,
                160.0,
            ),
        ];

        let h = resolve(&input, &mut elems, Some(0));
        let by_id = |id: &str| h.nodes.iter().find(|n| n.element_id == id).unwrap();

        // Twin "1." sections attach to their respective governing parents, including 11 pages back!
        assert_eq!(by_id("h2").parent_id.as_deref(), Some("h1"));
        assert_eq!(by_id("h4").parent_id.as_deref(), Some("h3"));
        assert_eq!(by_id("h5").parent_id.as_deref(), Some("h3"));
        assert_eq!(by_id("h5").parent_distance_pages, 11);
        // Exhibit A resets convention at root and parents its own "1."
        assert_eq!(by_id("h6").parent_id, None);
        assert_eq!(by_id("h7").parent_id.as_deref(), Some("h6"));
        // Passage extents stop cleanly before the next peer!
        assert_eq!((by_id("h1").start_order, by_id("h1").end_order), (1, 3));
        assert_eq!((by_id("h3").start_order, by_id("h3").end_order), (4, 7));
        assert_eq!((by_id("h6").start_order, by_id("h6").end_order), (8, 10));
    }

    #[test]
    fn short_all_caps_siblings_stay_flat() {
        let input = make_input(3);
        let mut elems = vec![
            elem(
                "h1",
                1,
                0,
                Role::Heading,
                "GENERAL COVERAGE",
                12.0,
                true,
                54.0,
                60.0,
            ),
            elem(
                "p1",
                1,
                1,
                Role::Paragraph,
                "Body prose.",
                10.0,
                false,
                54.0,
                90.0,
            ),
            elem("h2", 1, 2, Role::Heading, "SCOPE", 12.0, true, 54.0, 140.0),
            elem(
                "p2",
                2,
                3,
                Role::Paragraph,
                "Body prose.",
                10.0,
                false,
                54.0,
                90.0,
            ),
            elem("h3", 2, 4, Role::Heading, "LOSSES", 12.0, true, 54.0, 140.0),
            elem(
                "p3",
                3,
                5,
                Role::Paragraph,
                "Body prose.",
                10.0,
                false,
                54.0,
                90.0,
            ),
            elem("h4", 3, 6, Role::Heading, "LIMITS", 12.0, true, 54.0, 140.0),
        ];

        let h = resolve(&input, &mut elems, None);
        for id in ["h1", "h2", "h3", "h4"] {
            let n = h.nodes.iter().find(|n| n.element_id == id).unwrap();
            assert_eq!(n.depth, 1, "{id} should remain depth 1");
            assert_eq!(n.parent_id, None, "{id} should remain at root");
        }
    }

    #[test]
    fn equal_typography_policy_counters_learn_nesting_order() {
        let input = make_input(4);
        let mut elems = vec![
            elem(
                "h1",
                1,
                0,
                Role::Heading,
                "A. COVERAGE",
                9.0,
                true,
                42.0,
                60.0,
            ),
            elem(
                "h2",
                1,
                1,
                Role::Heading,
                "1. COVERED PROPERTY",
                9.0,
                true,
                42.0,
                100.0,
            ),
            elem(
                "h3",
                2,
                2,
                Role::Heading,
                "a. Debris Removal",
                9.0,
                true,
                42.0,
                60.0,
            ),
            elem(
                "h4",
                2,
                3,
                Role::Heading,
                "(b) Nuclear Hazard",
                9.0,
                true,
                42.0,
                100.0,
            ),
            elem(
                "h5",
                3,
                4,
                Role::Heading,
                "2. PROPERTY NOT COVERED",
                9.0,
                true,
                42.0,
                60.0,
            ),
            elem(
                "h6",
                4,
                5,
                Role::Heading,
                "B. EXCLUSIONS",
                9.0,
                true,
                42.0,
                60.0,
            ),
        ];

        let h = resolve(&input, &mut elems, None);
        let by_id = |id: &str| h.nodes.iter().find(|n| n.element_id == id).unwrap();
        assert_eq!(by_id("h1").parent_id, None);
        assert_eq!(by_id("h2").parent_id.as_deref(), Some("h1"));
        assert_eq!(by_id("h3").parent_id.as_deref(), Some("h2"));
        assert_eq!(by_id("h4").parent_id.as_deref(), Some("h3"));
        assert_eq!(by_id("h5").parent_id.as_deref(), Some("h1"));
        assert_eq!(by_id("h6").parent_id, None);
    }

    #[test]
    fn three_column_layout_does_not_treat_middle_column_as_indented() {
        let input = make_input(1);
        let mut elems = Vec::new();
        let mut ord = 0u32;
        for (col_idx, x) in [42.0_f32, 222.0, 402.0].into_iter().enumerate() {
            for row in 0..4 {
                elems.push(elem(
                    &format!("p-{col_idx}-{row}"),
                    1,
                    ord,
                    Role::Paragraph,
                    "Column prose line.",
                    8.0,
                    false,
                    x,
                    120.0 + row as f32 * 40.0,
                ));
                elems.last_mut().unwrap().bbox.w = 150.0;
                ord += 1;
            }
        }
        let h1_ord = ord;
        elems.push(elem(
            "h1",
            1,
            h1_ord,
            Role::Heading,
            "Single",
            15.0,
            true,
            42.0,
            60.0,
        ));
        elems.last_mut().unwrap().bbox.w = 120.0;
        let h2_ord = ord + 1;
        elems.push(elem(
            "h2",
            1,
            h2_ord,
            Role::Heading,
            "Married Filing Jointly",
            15.0,
            true,
            222.0,
            60.0,
        ));
        elems.last_mut().unwrap().bbox.w = 140.0;

        let h = resolve(&input, &mut elems, None);
        let n1 = h.nodes.iter().find(|n| n.element_id == "h1").unwrap();
        let n2 = h.nodes.iter().find(|n| n.element_id == "h2").unwrap();
        assert_eq!(n1.parent_id, None);
        assert_eq!(
            n2.parent_id, None,
            "middle column heading must stay a sibling, not indented under column 1"
        );
    }

    #[test]
    fn typographically_ambiguous_heading_records_uncertainty_and_alternatives() {
        let input = make_input(2);
        let mut elems = vec![
            elem(
                "h1",
                1,
                0,
                Role::Heading,
                "General Terms",
                14.0,
                true,
                54.0,
                60.0,
            ),
            elem(
                "h2",
                1,
                1,
                Role::Heading,
                "Liability Cap",
                12.0,
                true,
                54.0,
                120.0,
            ),
            // Smaller than both h1 and h2, unnumbered, same margin — genuinely plausible under either h2 or h1.
            elem(
                "h3",
                2,
                2,
                Role::Heading,
                "Special Notice",
                10.5,
                true,
                54.0,
                80.0,
            ),
        ];

        let h = resolve(&input, &mut elems, None);
        let n3 = h.nodes.iter().find(|n| n.element_id == "h3").unwrap();
        assert!(
            n3.uncertain,
            "close competing parents should flag uncertainty"
        );
        assert!(
            !n3.alternatives.is_empty(),
            "uncertain heading must record at least one plausible alternative parent"
        );
    }

    #[test]
    fn unmatched_bookmark_ancestor_isolates_extent_and_flags_uncertainty() {
        let mut input = make_input(4);
        input.outline = vec![
            crate::layout::OutlineItem {
                level: 1,
                title: "Coverage A".into(),
                page: 1,
                y: Some(60.0),
            },
            crate::layout::OutlineItem {
                level: 2,
                title: "Deductibles".into(),
                page: 2,
                y: Some(60.0),
            },
            crate::layout::OutlineItem {
                level: 1,
                title: "Coverage B".into(),
                page: 3,
                y: Some(60.0),
            },
            crate::layout::OutlineItem {
                level: 2,
                title: "Exclusions".into(),
                page: 4,
                y: Some(60.0),
            },
        ];

        let mut h1 = elem(
            "p1-e0",
            1,
            0,
            Role::Heading,
            "Coverage A",
            16.0,
            true,
            54.0,
            60.0,
        );
        h1.evidence = Evidence::Declared;
        h1.level = Some(1);
        let p1 = elem(
            "p1-e1",
            1,
            1,
            Role::Paragraph,
            "Coverage A terms.",
            10.0,
            false,
            54.0,
            100.0,
        );
        let mut h2 = elem(
            "p2-e0",
            2,
            2,
            Role::Heading,
            "Deductibles",
            13.0,
            true,
            54.0,
            60.0,
        );
        h2.evidence = Evidence::Declared;
        h2.level = Some(2);
        let p2 = elem(
            "p2-e1",
            2,
            3,
            Role::Paragraph,
            "Deductible terms.",
            10.0,
            false,
            54.0,
            100.0,
        );
        // Page 3 has a rasterized/bitmap heading ("Coverage B") — Picture only, no text heading!
        let pic3 = elem("p3-e0", 3, 4, Role::Picture, "", 0.0, false, 54.0, 60.0);
        let p3 = elem(
            "p3-e1",
            3,
            5,
            Role::Paragraph,
            "Coverage B terms.",
            10.0,
            false,
            54.0,
            100.0,
        );
        let mut h4 = elem(
            "p4-e0",
            4,
            6,
            Role::Heading,
            "Exclusions",
            13.0,
            true,
            54.0,
            60.0,
        );
        h4.evidence = Evidence::Declared;
        h4.level = Some(2);
        let p4 = elem(
            "p4-e1",
            4,
            7,
            Role::Paragraph,
            "Coverage B exclusions.",
            10.0,
            false,
            54.0,
            100.0,
        );

        let mut elems = vec![h1, p1, h2, p2, pic3, p3, h4, p4];
        let h = resolve(&input, &mut elems, None);
        let by_title = |t: &str| h.nodes.iter().find(|n| n.title == t).unwrap();

        let cov_a = by_title("Coverage A");
        let cov_b = by_title("Coverage B");
        let excl = by_title("Exclusions");

        assert_eq!(cov_b.source, HierarchySource::UnmatchedBookmark);
        assert!(cov_b.missing_from_text);
        assert!(cov_b.uncertain);
        assert_eq!(cov_b.depth, 1);
        assert_eq!(cov_b.start_page, 3);
        assert_eq!(cov_b.end_page, 4);

        // Coverage A must stop cleanly at page 2 (order 3) — zero leakage into Coverage B or Exclusions!
        assert_eq!(cov_a.end_order, 3);
        assert_eq!(cov_a.end_page, 2);

        // Exclusions attaches to Coverage B (never Coverage A) and flags missing-parent uncertainty.
        assert_eq!(excl.parent_id.as_deref(), Some(cov_b.element_id.as_str()));
        assert_eq!(excl.depth, 2);
        assert!(excl.uncertain);
        assert!(excl.confidence < 0.85);
        assert_eq!(h.governing_section(5).unwrap().title, "Coverage B");
        assert_eq!(h.governing_section(7).unwrap().title, "Exclusions");
    }

    #[test]
    fn chapter_division_stays_at_root_after_larger_front_matter_heading() {
        let input = make_input(3);
        let mut elems = vec![
            elem(
                "h_ack",
                1,
                0,
                Role::Heading,
                "Acknowledgements",
                14.0,
                true,
                54.0,
                60.0,
            ),
            elem(
                "p_ack",
                1,
                1,
                Role::Paragraph,
                "Many people contributed to this guide.",
                10.0,
                false,
                54.0,
                90.0,
            ),
            elem(
                "h_ch1",
                2,
                2,
                Role::Heading,
                "CHAPTER ONE",
                13.0,
                true,
                54.0,
                60.0,
            ),
            elem(
                "h_11",
                2,
                3,
                Role::Heading,
                "1.1 PURPOSE",
                11.0,
                true,
                54.0,
                100.0,
            ),
            elem(
                "h_ch2",
                3,
                4,
                Role::Heading,
                "CHAPTER TWO",
                13.0,
                true,
                54.0,
                60.0,
            ),
        ];
        let h = resolve(&input, &mut elems, None);
        let by_id = |id: &str| h.nodes.iter().find(|n| n.element_id == id).unwrap();
        assert_eq!(by_id("h_ch1").parent_id, None);
        assert_eq!(by_id("h_ch1").depth, 1);
        assert_eq!(by_id("h_11").parent_id.as_deref(), Some("h_ch1"));
        assert_eq!(by_id("h_ch2").parent_id, None);
        assert_eq!(by_id("h_ch2").depth, 1);
    }
}
