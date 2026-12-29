//! Cross-reference detection and scope-aware destination resolution.
//!
//! Traces printed references (sections, clauses, exhibits, appendices, figures,
//! tables, footnotes/endnotes, and printed folios) to their target elements and
//! governing hierarchy paths. Missing targets stay missing; genuinely ambiguous
//! references retain every conflicting candidate target with its provenance.
use super::hierarchy::{Hierarchy, norm_key};
use super::{DocumentInput, Element, Role};
use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    Section,
    Attachment,
    Figure,
    Table,
    Footnote,
    Endnote,
    PageFolio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceStatus {
    Resolved,
    Ambiguous,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReferenceTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_order: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    /// Resolved 1-based PDF page index.
    pub page: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printed_folio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Governing heading titles from outermost to target.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<String>,
    pub confidence: f32,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CrossReference {
    pub source_order: u32,
    pub source_id: String,
    pub source_page: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub governing_order: Option<u32>,
    /// Byte span `[start, end)` within the source element's text.
    pub span: [u32; 2],
    pub mention: String,
    pub kind: ReferenceKind,
    pub status: ReferenceStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<ReferenceTarget>,
}

// -----------------------------------------------------------------------------
// Printed folio <-> PDF page map (distinguishes Roman/Arabic folios from PDF index)
// -----------------------------------------------------------------------------

#[derive(Default)]
struct FolioMap {
    /// Lowercased printed folio string ("iv", "14") -> list of 1-based PDF pages carrying it.
    to_pdf_pages: HashMap<String, Vec<u32>>,
    /// Most corroborated Arabic offset (`pdf_page - printed_folio`) when consistent.
    arabic_offset: Option<i64>,
}

fn parse_folio_token(s: &str) -> Option<(String, Option<i64>)> {
    let t = s
        .trim()
        .trim_matches(|c: char| "-–—|[]().".contains(c))
        .trim();
    if t.is_empty() || t.len() > 8 {
        return None;
    }
    if t.bytes().all(|b| b.is_ascii_digit()) {
        let n: i64 = t.parse().ok()?;
        if (1..=20000).contains(&n) {
            return Some((t.to_owned(), Some(n)));
        }
        return None;
    }
    let lower = t.to_ascii_lowercase();
    if lower
        .bytes()
        .all(|b| matches!(b, b'i' | b'v' | b'x' | b'l' | b'c'))
        && lower.len() <= 6
    {
        return Some((lower, None));
    }
    None
}

fn build_folio_map(elements: &[Element]) -> FolioMap {
    let mut map = FolioMap::default();
    let mut offsets: HashMap<i64, usize> = HashMap::new();
    for e in elements {
        if !matches!(e.role, Role::PageNumber | Role::Header | Role::Footer) {
            continue;
        }
        let tokens: Vec<&str> = e.text.split_whitespace().collect();
        let cand = if e.role == Role::PageNumber && tokens.len() <= 3 {
            tokens.iter().find_map(|tok| parse_folio_token(tok))
        } else if let Some(first) = tokens.first().and_then(|t| parse_folio_token(t)) {
            Some(first)
        } else {
            tokens.last().and_then(|t| parse_folio_token(t))
        };
        if let Some((label, arabic)) = cand {
            let entry = map.to_pdf_pages.entry(label).or_default();
            if !entry.contains(&e.page) {
                entry.push(e.page);
            }
            if let Some(n) = arabic {
                *offsets.entry(i64::from(e.page) - n).or_default() += 1;
            }
        }
    }
    if let Some((&off, &votes)) = offsets.iter().max_by_key(|(_, v)| **v)
        && votes >= 3
    {
        map.arabic_offset = Some(off);
    }
    map
}

// -----------------------------------------------------------------------------
// Target index built from Hierarchy + Elements
// -----------------------------------------------------------------------------

struct IndexedTarget {
    order: u32,
    id: String,
    page: u32,
    title: String,
    path: Vec<String>,
    /// Ancestor orders including self, for scope/subtree checks.
    chain_orders: Vec<u32>,
    /// Normalized lowercase label key(s), e.g. "section 1.2", "1.2", "exhibit a", "a.1".
    keys: Vec<String>,
    /// Scope tokens from ancestors (e.g. "exhibit a", "commercial property", "appendix a").
    scope_keys: Vec<String>,
    kind: ReferenceKind,
}

fn extract_heading_keys(title: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let trimmed = title.trim();
    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.is_empty() {
        return keys;
    }
    let first_clean = words[0]
        .trim_start_matches(['(', '§'])
        .trim_end_matches(['.', ')', ':', ',', '—', '–', '-']);
    let lower_first = first_clean.to_ascii_lowercase();

    // Named divisions: "Exhibit A", "Appendix A", "Article II", "Section 1.2", "Chapter 3", "Part One"
    if matches!(
        lower_first.as_str(),
        "exhibit"
            | "appendix"
            | "annex"
            | "schedule"
            | "attachment"
            | "addendum"
            | "article"
            | "section"
            | "chapter"
            | "part"
            | "rule"
            | "clause"
    ) && words.len() >= 2
    {
        let id_tok = words[1]
            .trim_end_matches(['.', ')', ':', ',', '—', '–', '-'])
            .to_ascii_lowercase();
        if !id_tok.is_empty() && id_tok.len() <= 12 {
            keys.push(format!("{lower_first} {id_tok}"));
            keys.push(id_tok);
        }
    } else if !first_clean.is_empty()
        && first_clean.len() <= 12
        && (first_clean.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            || (first_clean.len() == 1 && first_clean.bytes().all(|b| b.is_ascii_alphabetic()))
            || first_clean.contains('.')
                && first_clean
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.'))
    {
        keys.push(first_clean.to_ascii_lowercase());
    }
    // Also index normalized full title (for references like "Exclusions" or "Commercial Property")
    let nk = norm_key(trimmed);
    if nk.len() >= 4 {
        keys.push(nk);
    }
    keys
}

fn index_targets(elements: &[Element], hierarchy: &Hierarchy) -> Vec<IndexedTarget> {
    let mut targets = Vec::new();
    let order_to_title: HashMap<u32, &str> = hierarchy
        .nodes
        .iter()
        .map(|n| (n.order, n.title.as_str()))
        .collect();

    // 1. Headings & Attachments from Hierarchy
    for node in &hierarchy.nodes {
        let mut path: Vec<String> = node
            .ancestor_orders
            .iter()
            .filter_map(|o| order_to_title.get(o).map(|s| (*s).to_owned()))
            .collect();
        path.push(node.title.clone());

        let mut chain_orders = node.ancestor_orders.clone();
        chain_orders.push(node.order);

        let mut keys = extract_heading_keys(&node.title);
        // Composite path key from immediate parent counter + self counter (e.g. parent "A. COVERAGE" + self "1. Covered Buildings" -> "a.1")
        if let Some(&par_ord) = node.ancestor_orders.last()
            && let Some(par_title) = order_to_title.get(&par_ord)
        {
            let p_tok = par_title
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches(['.', ')', ':']);
            let c_tok = node
                .title
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches(['.', ')', ':']);
            if p_tok.len() == 1
                && p_tok.bytes().all(|b| b.is_ascii_alphabetic())
                && !c_tok.is_empty()
                && c_tok.len() <= 4
                && c_tok.bytes().all(|b| b.is_ascii_digit())
            {
                keys.push(format!("{}.{}", p_tok.to_ascii_lowercase(), c_tok));
            }
        }

        let mut scope_keys = Vec::new();
        for anc_title in &path {
            scope_keys.extend(extract_heading_keys(anc_title));
        }

        let lower = node.title.trim().to_ascii_lowercase();
        let kind = if [
            "exhibit",
            "appendix",
            "annex",
            "schedule",
            "attachment",
            "addendum",
        ]
        .iter()
        .any(|kw| lower.starts_with(kw))
        {
            ReferenceKind::Attachment
        } else {
            ReferenceKind::Section
        };

        targets.push(IndexedTarget {
            order: node.order,
            id: node.element_id.clone(),
            page: node.page,
            title: node.title.clone(),
            path,
            chain_orders,
            keys,
            scope_keys,
            kind,
        });
    }

    // 2. Captions, Figures, Tables, and Footnotes
    static CAPTION_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(figure|fig\.?|table|tbl\.?|chart|plate)\s+([A-Z0-9]+(?:\.[0-9]+)*)\b")
            .unwrap()
    });
    static FOOTNOTE_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(\d{1,3})[.)]?\s+\S").unwrap());

    for e in elements {
        let trimmed = e.text.trim();
        if matches!(e.role, Role::Caption | Role::Heading | Role::Paragraph)
            && let Some(cap) = CAPTION_RE.captures(trimmed)
        {
            let kind_word = cap[1].to_ascii_lowercase();
            let id = cap[2].to_ascii_lowercase();
            let kind = if kind_word.starts_with("tab") || kind_word.starts_with("tbl") {
                ReferenceKind::Table
            } else {
                ReferenceKind::Figure
            };
            let prefix = if kind == ReferenceKind::Table {
                "table"
            } else {
                "figure"
            };
            let chain = hierarchy.governing_chain(e.order);
            let path: Vec<String> = chain.iter().map(|n| n.title.clone()).collect();
            let chain_orders: Vec<u32> = chain.iter().map(|n| n.order).collect();
            targets.push(IndexedTarget {
                order: e.order,
                id: e.id.clone(),
                page: e.page,
                title: trimmed.chars().take(100).collect(),
                path,
                chain_orders,
                keys: vec![format!("{prefix} {id}")],
                scope_keys: Vec::new(),
                kind,
            });
        }
        if e.role == Role::Footnote
            && let Some(cap) = FOOTNOTE_RE.captures(trimmed)
        {
            let num = cap[1].to_owned();
            let chain = hierarchy.governing_chain(e.order);
            let path: Vec<String> = chain.iter().map(|n| n.title.clone()).collect();
            let chain_orders: Vec<u32> = chain.iter().map(|n| n.order).collect();
            targets.push(IndexedTarget {
                order: e.order,
                id: e.id.clone(),
                page: e.page,
                title: trimmed.chars().take(100).collect(),
                path,
                chain_orders,
                keys: vec![format!("note {num}")],
                scope_keys: Vec::new(),
                kind: ReferenceKind::Footnote,
            });
        }
    }

    targets
}

// -----------------------------------------------------------------------------
// Reference mention extraction & scope-aware resolution
// -----------------------------------------------------------------------------

#[derive(Debug)]
struct Mention {
    start: usize,
    end: usize,
    text: String,
    kind: ReferenceKind,
    target_key: String,
    scope_qualifier: Option<String>,
    direction: Option<Direction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Above,
    Below,
}

fn direction_hint(surrounding: &str) -> Option<Direction> {
    let lower = surrounding.to_ascii_lowercase();
    if lower.contains(" above") || lower.contains(" preceding") || lower.contains(" supra") {
        Some(Direction::Above)
    } else if lower.contains(" below") || lower.contains(" following") || lower.contains(" infra") {
        Some(Direction::Below)
    } else {
        None
    }
}

fn extract_mentions(e: &Element) -> Vec<Mention> {
    // Pattern 1: Scoped attachment + section ("Exhibit A, Section 1", "Appendix A, Section A.1",
    // "Section 1.2 of Exhibit A", "Article II, Section 1")
    static SCOPED_BEFORE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(Exhibit|Appendix|Annex|Schedule|Article|Part|Chapter)\s+([A-Z0-9]+|[IVXLC]+)\s*,\s*(?:Section|Sec\.?|Clause|Rule|§)\s*([A-Z0-9]+(?:\.[0-9]+)*)",
        )
        .unwrap()
    });
    static SCOPED_AFTER_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:Section|Sec\.?|Clause|Rule|§)\s*([A-Z0-9]+(?:\.[0-9]+)*)\s+(?:of|in|under)\s+(Exhibit|Appendix|Annex|Schedule|Article|Part|Chapter)\s+([A-Z0-9]+|[IVXLC]+)",
        )
        .unwrap()
    });
    // Pattern 2: Unscoped Section / Article / Chapter / Part / Clause / Rule
    static SECTION_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:(Section|Sec\.?|Article|Art\.?|Chapter|Part|Clause|Rule)\s+|§\s*)([A-Z](?:\.[0-9]+)+|[0-9]+(?:\.[0-9]+)*|[IVXLC]{1,5}|[A-Z])\b",
        )
        .unwrap()
    });
    // Pattern 3: Standalone Attachment ("Exhibit A", "Exhibit B", "Appendix C", "Schedule 1")
    static ATTACH_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(Exhibit|Appendix|Annex|Schedule)\s+([A-Z](?:-\d+)?|\d+|[IVXLC]{1,4})\b")
            .unwrap()
    });
    // Pattern 4: Figure & Table references ("Figure 1", "Fig. 2.3", "Table 4", "Table A")
    static FIG_TAB_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(Figure|Fig\.?|Table|Tbl\.?)\s+([A-Z0-9]+(?:\.[0-9]+)*)\b").unwrap()
    });
    // Pattern 5: Page folio reference ("see page 14", "on page iv", "p. 22")
    static PAGE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:see\s+|on\s+|at\s+)?(?:page|p\.)\s+([0-9]{1,5}|[ivxlc]{1,6})\b")
            .unwrap()
    });

    let text = &e.text;
    let mut mentions: Vec<Mention> = Vec::new();
    let mut covered: Vec<(usize, usize)> = Vec::new();
    let overlaps = |covered: &[(usize, usize)], s: usize, en: usize| {
        covered.iter().any(|&(a, b)| s < b && a < en)
    };

    fn slice_after(s: &str, pos: usize, max_bytes: usize) -> &str {
        let mut end = s.len().min(pos.saturating_add(max_bytes));
        while end > pos && !s.is_char_boundary(end) {
            end -= 1;
        }
        &s[pos..end]
    }
    fn slice_before(s: &str, pos: usize, max_bytes: usize) -> &str {
        let mut start = pos.saturating_sub(max_bytes);
        while start < pos && !s.is_char_boundary(start) {
            start += 1;
        }
        &s[start..pos]
    }

    for cap in SCOPED_BEFORE_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        let scope = format!(
            "{} {}",
            cap[1].to_ascii_lowercase(),
            cap[2].to_ascii_lowercase()
        );
        let key = cap[3].to_ascii_lowercase();
        let tail = slice_after(text, m.end(), 20);
        covered.push((m.start(), m.end()));
        mentions.push(Mention {
            start: m.start(),
            end: m.end(),
            text: m.as_str().to_owned(),
            kind: ReferenceKind::Section,
            target_key: key,
            scope_qualifier: Some(scope),
            direction: direction_hint(tail),
        });
    }

    for cap in SCOPED_AFTER_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&covered, m.start(), m.end()) {
            continue;
        }
        let key = cap[1].to_ascii_lowercase();
        let scope = format!(
            "{} {}",
            cap[2].to_ascii_lowercase(),
            cap[3].to_ascii_lowercase()
        );
        covered.push((m.start(), m.end()));
        mentions.push(Mention {
            start: m.start(),
            end: m.end(),
            text: m.as_str().to_owned(),
            kind: ReferenceKind::Section,
            target_key: key,
            scope_qualifier: Some(scope),
            direction: None,
        });
    }

    for cap in ATTACH_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&covered, m.start(), m.end()) {
            continue;
        }
        let key = format!(
            "{} {}",
            cap[1].to_ascii_lowercase(),
            cap[2].to_ascii_lowercase()
        );
        covered.push((m.start(), m.end()));
        mentions.push(Mention {
            start: m.start(),
            end: m.end(),
            text: m.as_str().to_owned(),
            kind: ReferenceKind::Attachment,
            target_key: key,
            scope_qualifier: None,
            direction: None,
        });
    }

    for cap in SECTION_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&covered, m.start(), m.end()) {
            continue;
        }
        let raw_word = cap.get(1).map_or("Section", |x| x.as_str());
        let word = raw_word.to_ascii_lowercase();
        let id = cap[2].to_ascii_lowercase();
        // Avoid matching "Part A" inside ordinary prose if id is a lowercase article word like "a"
        if id == "a" && cap[2].chars().all(char::is_lowercase) {
            continue;
        }
        let prefix_ctx = slice_before(text, m.start(), 36);
        let starts_upper = raw_word.chars().next().is_some_and(char::is_uppercase);
        let is_symbol = raw_word.starts_with('§');
        if !starts_upper && !is_symbol {
            let p_low = prefix_ctx.to_ascii_lowercase();
            let has_cue = [
                "see ",
                "under ",
                "in ",
                "per ",
                "pursuant to ",
                "subject to ",
                "except ",
                "defined in ",
                "described in ",
                "refer to ",
                "of ",
                "compare ",
                "cf. ",
                "above ",
                "below ",
            ]
            .iter()
            .any(|cue| p_low.ends_with(cue) || p_low.contains(cue));
            if !has_cue {
                continue;
            }
        }
        let tail = slice_after(text, m.end(), 20);
        let canonical = match word.trim_end_matches('.') {
            "art" => "article",
            "sec" => "section",
            other => other,
        };
        // Check for an explicit preceding uppercase scope like "COMMERCIAL PROPERTY Section B.1"
        let pre_scope = extract_preceding_caps_scope(prefix_ctx);
        covered.push((m.start(), m.end()));
        mentions.push(Mention {
            start: m.start(),
            end: m.end(),
            text: m.as_str().to_owned(),
            kind: ReferenceKind::Section,
            target_key: if matches!(canonical, "article" | "chapter" | "part") {
                format!("{canonical} {id}")
            } else {
                id
            },
            scope_qualifier: pre_scope,
            direction: direction_hint(tail),
        });
    }

    for cap in FIG_TAB_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&covered, m.start(), m.end()) {
            continue;
        }
        let kw = cap[1].to_ascii_lowercase();
        let is_table = kw.starts_with("tab") || kw.starts_with("tbl");
        let id = cap[2].to_ascii_lowercase();
        covered.push((m.start(), m.end()));
        mentions.push(Mention {
            start: m.start(),
            end: m.end(),
            text: m.as_str().to_owned(),
            kind: if is_table {
                ReferenceKind::Table
            } else {
                ReferenceKind::Figure
            },
            target_key: format!("{} {id}", if is_table { "table" } else { "figure" }),
            scope_qualifier: None,
            direction: None,
        });
    }

    for cap in PAGE_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&covered, m.start(), m.end()) {
            continue;
        }
        covered.push((m.start(), m.end()));
        mentions.push(Mention {
            start: m.start(),
            end: m.end(),
            text: m.as_str().to_owned(),
            kind: ReferenceKind::PageFolio,
            target_key: cap[1].to_ascii_lowercase(),
            scope_qualifier: None,
            direction: None,
        });
    }

    // Pattern 6: Raised superscript footnote marks in spans
    for span in &e.spans {
        if !span.superscript {
            continue;
        }
        let s = span.start as usize;
        let en = (span.end as usize).min(text.len());
        if s >= en || !text.is_char_boundary(s) || !text.is_char_boundary(en) {
            continue;
        }
        let sub = text[s..en].trim();
        if !sub.is_empty() && sub.len() <= 3 && sub.bytes().all(|b| b.is_ascii_digit()) {
            mentions.push(Mention {
                start: s,
                end: en,
                text: sub.to_owned(),
                kind: ReferenceKind::Footnote,
                target_key: format!("note {sub}"),
                scope_qualifier: None,
                direction: None,
            });
        }
    }

    mentions
}

fn extract_preceding_caps_scope(prefix: &str) -> Option<String> {
    let words: Vec<&str> = prefix
        .split_whitespace()
        .rev()
        .take_while(|w| {
            w.len() >= 2
                && w.chars().any(char::is_alphabetic)
                && w.chars()
                    .filter(|c| c.is_alphabetic())
                    .all(char::is_uppercase)
        })
        .collect();
    if words.len() >= 2 {
        let phrase: String = words.into_iter().rev().collect::<Vec<_>>().join(" ");
        Some(norm_key(&phrase))
    } else {
        None
    }
}

/// Resolve all cross-references across the document against the reconstructed hierarchy.
pub(crate) fn resolve(
    input: &DocumentInput,
    elements: &[Element],
    hierarchy: &Hierarchy,
) -> Vec<CrossReference> {
    if elements.is_empty() {
        return Vec::new();
    }
    let targets = index_targets(elements, hierarchy);
    let folios = build_folio_map(elements);
    let page_links: HashMap<u32, &[super::Link]> = input
        .pages
        .iter()
        .map(|p| (p.number, p.links.as_slice()))
        .collect();

    let mut out = Vec::new();
    const MAX_REFS: usize = 4000;

    for e in elements {
        if out.len() >= MAX_REFS {
            break;
        }
        if !matches!(
            e.role,
            Role::Paragraph | Role::ListItem | Role::Footnote | Role::Caption
        ) {
            continue;
        }
        let mentions = extract_mentions(e);
        if mentions.is_empty() {
            continue;
        }
        let gov_chain = hierarchy.governing_chain(e.order);
        let gov_order = gov_chain.last().map(|n| n.order);
        let gov_orders: Vec<u32> = gov_chain.iter().map(|n| n.order).collect();

        for m in mentions {
            if out.len() >= MAX_REFS {
                break;
            }
            if e.role == Role::Caption
                && m.start == 0
                && matches!(m.kind, ReferenceKind::Table | ReferenceKind::Figure)
            {
                continue;
            }
            // Page folio references resolve via FolioMap (not heading targets).
            if m.kind == ReferenceKind::PageFolio {
                let mut resolved = Vec::new();
                if let Some(pages) = folios.to_pdf_pages.get(&m.target_key) {
                    for &p in pages {
                        resolved.push(ReferenceTarget {
                            element_order: None,
                            element_id: None,
                            page: p,
                            printed_folio: Some(m.target_key.clone()),
                            title: None,
                            path: Vec::new(),
                            confidence: if pages.len() == 1 { 0.92 } else { 0.55 },
                            reason: format!("matched printed folio '{}'", m.target_key),
                        });
                    }
                } else if let Some(off) = folios.arabic_offset
                    && let Ok(n) = m.target_key.parse::<i64>()
                    && let Ok(pdf_p) = u32::try_from(n + off)
                    && (1..=input.pages.len() as u32).contains(&pdf_p)
                {
                    resolved.push(ReferenceTarget {
                        element_order: None,
                        element_id: None,
                        page: pdf_p,
                        printed_folio: Some(m.target_key.clone()),
                        title: None,
                        path: Vec::new(),
                        confidence: 0.78,
                        reason: format!("corroborated folio offset ({off:+})"),
                    });
                }
                let status = match resolved.len() {
                    0 => ReferenceStatus::Missing,
                    1 => ReferenceStatus::Resolved,
                    _ => ReferenceStatus::Ambiguous,
                };
                out.push(CrossReference {
                    source_order: e.order,
                    source_id: e.id.clone(),
                    source_page: e.page,
                    governing_order: gov_order,
                    span: [m.start as u32, m.end as u32],
                    mention: m.text,
                    kind: m.kind,
                    status,
                    targets: resolved,
                });
                continue;
            }

            // Footnotes: prefer same-page footnote first, then chapter-scoped endnote.
            if m.kind == ReferenceKind::Footnote {
                let same_page: Vec<&IndexedTarget> = targets
                    .iter()
                    .filter(|t| {
                        t.kind == ReferenceKind::Footnote
                            && t.page == e.page
                            && t.keys.contains(&m.target_key)
                    })
                    .collect();
                let mut resolved: Vec<ReferenceTarget> = same_page
                    .into_iter()
                    .map(|t| ReferenceTarget {
                        element_order: Some(t.order),
                        element_id: Some(t.id.clone()),
                        page: t.page,
                        printed_folio: None,
                        title: Some(t.title.clone()),
                        path: t.path.clone(),
                        confidence: 0.95,
                        reason: "same-page footnote".into(),
                    })
                    .collect();
                let mut kind = ReferenceKind::Footnote;
                if resolved.is_empty() {
                    // Look for chapter-scoped endnote under a "Notes"/"Endnotes" heading
                    let top_anc = gov_orders.first().copied();
                    let endnotes: Vec<&IndexedTarget> = targets
                        .iter()
                        .filter(|t| {
                            t.kind == ReferenceKind::Footnote
                                && t.keys.contains(&m.target_key)
                                && t.page >= e.page
                                && top_anc.is_none_or(|a| t.chain_orders.contains(&a))
                        })
                        .collect();
                    if !endnotes.is_empty() {
                        kind = ReferenceKind::Endnote;
                        for t in endnotes {
                            resolved.push(ReferenceTarget {
                                element_order: Some(t.order),
                                element_id: Some(t.id.clone()),
                                page: t.page,
                                printed_folio: None,
                                title: Some(t.title.clone()),
                                path: t.path.clone(),
                                confidence: 0.80,
                                reason: "chapter-scoped endnote".into(),
                            });
                        }
                    }
                }
                let status = match resolved.len() {
                    0 => ReferenceStatus::Missing,
                    1 => ReferenceStatus::Resolved,
                    _ => ReferenceStatus::Ambiguous,
                };
                out.push(CrossReference {
                    source_order: e.order,
                    source_id: e.id.clone(),
                    source_page: e.page,
                    governing_order: gov_order,
                    span: [m.start as u32, m.end as u32],
                    mention: m.text,
                    kind,
                    status,
                    targets: resolved,
                });
                continue;
            }

            // Section, Attachment, Figure, Table resolution
            let mut scored: Vec<(f32, &IndexedTarget, String)> = Vec::new();
            let linked_pages: Vec<u32> = page_links
                .get(&e.page)
                .map(|links| {
                    links
                        .iter()
                        .filter(|l| l.rect.intersection_area(&e.bbox) > 0.0)
                        .filter_map(|l| l.page)
                        .collect()
                })
                .unwrap_or_default();

            for t in &targets {
                if t.order == e.order {
                    continue;
                }
                let kind_ok = match m.kind {
                    ReferenceKind::Section => {
                        matches!(t.kind, ReferenceKind::Section | ReferenceKind::Attachment)
                    }
                    k => t.kind == k,
                };
                if !kind_ok || !t.keys.iter().any(|k| k == &m.target_key) {
                    continue;
                }

                // If an explicit scope qualifier was stated ("Exhibit A", "Commercial Property"),
                // require the target's ancestor/scope chain to match it.
                if let Some(ref scope) = m.scope_qualifier {
                    let scope_norm = norm_key(scope);
                    let in_scope = t
                        .scope_keys
                        .iter()
                        .any(|sk| sk == scope || norm_key(sk) == scope_norm);
                    if !in_scope {
                        continue;
                    }
                }

                let mut score = 20.0_f32;
                let mut why = Vec::new();
                if m.scope_qualifier.is_some() {
                    score += 40.0;
                    why.push("explicit scope match");
                }
                if linked_pages.contains(&t.page) {
                    score += 50.0;
                    why.push("PDF internal link");
                }
                // Shared ancestor depth (same Part / Coverage / Article / Exhibit!)
                let shared = gov_orders
                    .iter()
                    .zip(&t.chain_orders)
                    .take_while(|(a, b)| a == b)
                    .count();
                if shared > 0 {
                    score += (shared as f32) * 18.0;
                    why.push("same governing section subtree");
                }
                // Direction hint ("above" / "below")
                if let Some(dir) = m.direction {
                    let matches_dir = match dir {
                        Direction::Above => t.order < e.order,
                        Direction::Below => t.order > e.order,
                    };
                    if matches_dir {
                        score += 16.0;
                        why.push("matches direction qualifier");
                    } else {
                        score -= 20.0;
                    }
                }
                // Prefer exact kind match
                if t.kind == m.kind {
                    score += 5.0;
                }
                // Mild proximity tie-breaker only when no explicit scope was given
                if m.scope_qualifier.is_none() {
                    let page_dist = e.page.abs_diff(t.page) as f32;
                    score -= (page_dist * 0.05).min(4.0);
                }
                let reason = if why.is_empty() {
                    "unique label match".into()
                } else {
                    why.join(", ")
                };
                scored.push((score, t, reason));
            }

            scored.sort_by(|a, b| b.0.total_cmp(&a.0));
            let (status, resolved) = if scored.is_empty() {
                (ReferenceStatus::Missing, Vec::new())
            } else if scored.len() == 1 || scored[0].0 - scored[1].0 >= 10.0 {
                let (best_s, t, why) = &scored[0];
                let margin = if scored.len() >= 2 {
                    best_s - scored[1].0
                } else {
                    30.0
                };
                let conf = (1.0 / (1.0 + (-margin / 10.0).exp())).clamp(0.55, 0.99);
                (
                    ReferenceStatus::Resolved,
                    vec![ReferenceTarget {
                        element_order: Some(t.order),
                        element_id: Some(t.id.clone()),
                        page: t.page,
                        printed_folio: None,
                        title: Some(t.title.clone()),
                        path: t.path.clone(),
                        confidence: (conf * 1000.0).round() / 1000.0,
                        reason: why.clone(),
                    }],
                )
            } else {
                // Conflicting targets within margin: preserve ALL plausible candidates!
                let top = scored[0].0;
                let kept: Vec<ReferenceTarget> = scored
                    .iter()
                    .filter(|(s, _, _)| top - *s < 10.0)
                    .take(4)
                    .map(|(_, t, why)| ReferenceTarget {
                        element_order: Some(t.order),
                        element_id: Some(t.id.clone()),
                        page: t.page,
                        printed_folio: None,
                        title: Some(t.title.clone()),
                        path: t.path.clone(),
                        confidence: 0.5,
                        reason: format!("conflicting candidate: {why}"),
                    })
                    .collect();
                (ReferenceStatus::Ambiguous, kept)
            };

            out.push(CrossReference {
                source_order: e.order,
                source_id: e.id.clone(),
                source_page: e.page,
                governing_order: gov_order,
                span: [m.start as u32, m.end as u32],
                mention: m.text,
                kind: m.kind,
                status,
                targets: resolved,
            });
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Origin, PageInput, Rect, Span, hierarchy};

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

    fn el(
        id: &str,
        page: u32,
        order: u32,
        role: Role,
        text: &str,
        size: f32,
        bold: bool,
    ) -> Element {
        Element {
            formula: None,
            id: id.to_owned(),
            page,
            role,
            text: text.to_owned(),
            bbox: Rect {
                x: 54.0,
                y: 100.0,
                w: 400.0,
                h: size,
            },
            image_asset: None,
            chart: None,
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
            contents: false,
            repeated: false,
            origin: Origin::Native,
            evidence: crate::layout::Evidence::Layout,
            confidence: 1.0,
            words: Vec::new(),
        }
    }

    #[test]
    fn resolves_scoped_twins_ambiguous_conflicts_missing_and_folios() {
        let input = make_input(6);
        // Pages 1..2 carry Roman folios i, ii; pages 3..6 carry Arabic folios 1..4!
        let mut elems = vec![
            el("f1", 1, 0, Role::Footer, "i", 9.0, false),
            el("f2", 2, 1, Role::Footer, "ii", 9.0, false),
            el("h1", 3, 2, Role::Heading, "A. COVERAGE", 14.0, true),
            el(
                "h2",
                3,
                3,
                Role::Heading,
                "1. Covered Buildings",
                12.0,
                true,
            ),
            el("f3", 3, 4, Role::Footer, "1", 9.0, false),
            el("h3", 4, 5, Role::Heading, "B. EXCLUSIONS", 14.0, true),
            el(
                "h4",
                4,
                6,
                Role::Heading,
                "1. Governmental Action",
                12.0,
                true,
            ),
            el(
                "c1",
                4,
                7,
                Role::Caption,
                "Table 1. Deductible Schedule",
                10.0,
                true,
            ),
            el(
                "fn1",
                4,
                8,
                Role::Footnote,
                "1 Applies only to commercial policies.",
                8.5,
                false,
            ),
            el("f4", 4, 9, Role::Footer, "2", 9.0, false),
            el("h7", 5, 10, Role::Heading, "C. CONDITIONS", 14.0, true),
            el(
                "p1",
                5,
                11,
                Role::Paragraph,
                "See Section A.1, Section B.1, Exhibit A, Section 1, Table 1, Exhibit B, and page 2.",
                10.0,
                false,
            ),
            el(
                "p2",
                5,
                12,
                Role::Paragraph,
                "See Section 1 for conflicting rules.",
                10.0,
                false,
            ),
            el("f5", 5, 13, Role::Footer, "3", 9.0, false),
            el(
                "h5",
                6,
                14,
                Role::Heading,
                "EXHIBIT A — ENDORSEMENTS",
                14.0,
                true,
            ),
            el(
                "h6",
                6,
                15,
                Role::Heading,
                "1. Ordinance or Law",
                12.0,
                true,
            ),
            el("f6", 6, 16, Role::Footer, "4", 9.0, false),
        ];
        // Add a superscript footnote reference on page 4
        let mut p_fn = el(
            "p_fn",
            4,
            17,
            Role::Paragraph,
            "Standard limit applies1 here.",
            10.0,
            false,
        );
        p_fn.spans.push(Span {
            start: 22,
            end: 23,
            bold: false,
            italic: false,
            code: false,
            underline: false,
            strikeout: false,
            highlight: false,
            superscript: true,
            subscript: false,
            change: None,
            link: None,
        });
        elems.push(p_fn);
        for (i, e) in elems.iter_mut().enumerate() {
            e.order = i as u32;
        }

        let h = hierarchy::resolve(&input, &mut elems, None);
        let refs = resolve(&input, &elems, &h);

        let find_ref = |mention: &str| {
            refs.iter()
                .find(|r| r.mention == mention)
                .unwrap_or_else(|| {
                    panic!(
                        "missing ref for {mention:?}; got {:?}",
                        refs.iter().map(|r| &r.mention).collect::<Vec<_>>()
                    )
                })
        };

        // Scoped twins resolve to distinct targets
        assert_eq!(find_ref("Section A.1").status, ReferenceStatus::Resolved);
        assert_eq!(
            find_ref("Section A.1").targets[0].element_id.as_deref(),
            Some("h2")
        );
        assert_eq!(
            find_ref("Section B.1").targets[0].element_id.as_deref(),
            Some("h4")
        );
        assert_eq!(
            find_ref("Exhibit A, Section 1").targets[0]
                .element_id
                .as_deref(),
            Some("h6")
        );

        // Table and same-page footnote resolve cleanly
        assert_eq!(
            find_ref("Table 1").targets[0].element_id.as_deref(),
            Some("c1")
        );
        assert_eq!(find_ref("1").kind, ReferenceKind::Footnote);
        assert_eq!(find_ref("1").targets[0].element_id.as_deref(), Some("fn1"));

        // Printed folio "page 2" resolves to PDF page 4 (NOT PDF page 2 which has folio "ii"!)
        let pg = find_ref("page 2");
        assert_eq!(pg.status, ReferenceStatus::Resolved);
        assert_eq!(pg.targets[0].page, 4);
        assert_eq!(pg.targets[0].printed_folio.as_deref(), Some("2"));

        // Missing target stays honestly Missing
        let miss = find_ref("Exhibit B");
        assert_eq!(miss.status, ReferenceStatus::Missing);
        assert!(miss.targets.is_empty());

        // Unqualified "Section 1" inside C. CONDITIONS has 3 competing sibling-scope "1." targets -> Ambiguous!
        let amb = find_ref("Section 1");
        assert_eq!(amb.status, ReferenceStatus::Ambiguous);
        assert!(
            amb.targets.len() >= 2,
            "must preserve conflicting candidates"
        );
    }
}
