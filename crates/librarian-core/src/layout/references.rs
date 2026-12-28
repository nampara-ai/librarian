//! Cross-reference detection and scope-aware destination resolution.
//!
//! Traces printed references (sections, clauses, exhibits, appendices, figures,
//! tables, footnotes/endnotes, and printed folios) to their target elements and
//! governing hierarchy paths. Missing targets stay missing; genuinely ambiguous
//! references retain every conflicting candidate target with its provenance.
use super::hierarchy::{Hierarchy, norm_key};
use super::{DocumentInput, Element, Link, Rect, Role, Word};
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
    /// True when the mention requested a nested sub-clause (e.g. `Rule 12(b)(6)`)
    /// that is not separately headed, so resolution landed on its governing parent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parent_only: bool,
    /// Requested nested sub-clause suffix (e.g. `"(b)(6)"`) when `parent_only` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_subclause: Option<String>,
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
    /// Competing candidates retained when a direct PDF link disagrees with local scope.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<ReferenceTarget>,
    /// True when an internal PDF link on the mention disagreed with textual/structural scope.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub link_conflict: bool,
}

/// Normalize a scope identifier while preserving internal hyphens and dots
/// (so `"Exhibit A-1"` never collapses into `"Exhibit A"`).
fn norm_scope(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.trim().chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if matches!(ch, '-' | '.') && !prev_space {
            out.push(ch);
        } else if ch.is_whitespace() && !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim_end_matches([' ', '-', '.']).to_owned()
}

/// Trim trailing punctuation from a heading identifier token without stripping
/// a closing parenthesis that matches an opening parenthesis inside the token
/// (e.g. `"12(b)(6)."` -> `"12(b)(6)"`).
fn trim_id_token(tok: &str) -> &str {
    let mut s = tok.trim_end_matches(['.', ':', ',', '—', '–', '-']);
    while let Some(stripped) = s.strip_suffix(')') {
        let opens = s.bytes().filter(|&b| b == b'(').count();
        let closes = s.bytes().filter(|&b| b == b')').count();
        if closes > opens {
            s = stripped;
        } else {
            break;
        }
    }
    s.trim_end_matches(['.', ':', ',', '—', '–', '-'])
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
// Mention-level word alignment & PDF link attribution
// -----------------------------------------------------------------------------

fn word_match_len(text: &str, pos: usize, w: &Word) -> Option<usize> {
    let rest = text.get(pos..)?;
    let wt = w.text.trim();
    if wt.is_empty() {
        return None;
    }
    if rest.starts_with(wt) {
        return Some(wt.len());
    }
    // Line-end hyphen repair removes the trailing hyphen and joins directly onto the next word.
    let stem = wt.trim_end_matches(['-', '\u{00AD}', '\u{2010}', '\u{2011}']);
    if !stem.is_empty() && stem.len() < wt.len() && rest.starts_with(stem) {
        return Some(stem.len());
    }
    None
}

/// Align an element's source `Word` boxes to byte spans `[start, end)` in `e.text`.
///
/// Survives line-end hyphen repair, line wraps, paragraph splits, and Studio edits
/// (inserted, deleted, or modified words skip cleanly without shifting later mentions).
fn align_words_to_text(
    text: &str,
    word_ids: &[u32],
    page_words: &[Word],
) -> Vec<(usize, usize, Rect)> {
    let mut aligned = Vec::with_capacity(word_ids.len());
    let mut cursor = 0usize;

    let skip_ws = |mut p: usize| -> usize {
        while let Some(ch) = text[p..].chars().next() {
            if ch.is_whitespace() {
                p += ch.len_utf8();
            } else {
                break;
            }
        }
        p
    };

    for (idx, &wid) in word_ids.iter().enumerate() {
        let Some(w) = page_words.get(wid as usize) else {
            continue;
        };
        if w.text.trim().is_empty() {
            continue;
        }
        let pos = skip_ws(cursor);
        if pos >= text.len() {
            break;
        }
        if let Some(len) = word_match_len(text, pos, w) {
            aligned.push((pos, pos + len, w.bbox));
            cursor = pos + len;
            continue;
        }
        // Check whether this source word was deleted/replaced while the next word
        // matches right here at `pos`.
        let next_matches_here = word_ids
            .get(idx + 1)
            .and_then(|&nw| page_words.get(nw as usize))
            .is_some_and(|nw| word_match_len(text, pos, nw).is_some());
        if next_matches_here {
            continue;
        }
        // Bounded forward scan (for inserted/edited prefix words or split offsets).
        let limit = text.len().min(pos.saturating_add(128));
        let mut scan = pos;
        let mut found: Option<(usize, usize)> = None;
        while scan < limit {
            if let Some(len) = word_match_len(text, scan, w) {
                let confirmed = scan - pos <= 48
                    || word_ids
                        .get(idx + 1)
                        .and_then(|&nw| page_words.get(nw as usize))
                        .is_none_or(|nw| {
                            let after = skip_ws(scan + len);
                            word_match_len(text, after, nw).is_some()
                        });
                if confirmed {
                    found = Some((scan, len));
                    break;
                }
            }
            if let Some(ch) = text[scan..].chars().next() {
                scan += ch.len_utf8();
            } else {
                break;
            }
        }
        if let Some((start, len)) = found {
            aligned.push((start, start + len, w.bbox));
            cursor = start + len;
        }
    }

    aligned
}

fn rect_matches_link(word_rect: &Rect, link_rect: &Rect) -> bool {
    let inter = word_rect.intersection_area(link_rect);
    if inter <= 0.0 {
        return false;
    }
    if link_rect.contains_center(word_rect) || word_rect.contains_center(link_rect) {
        return true;
    }
    let min_area = word_rect.area().min(link_rect.area());
    min_area > 0.0 && inter >= 0.20 * min_area
}

/// Return internal PDF target pages for links whose rectangle intersects the
/// specific mention span `[m_start, m_end)` — never attributing links from
/// neighboring phrases in the same paragraph.
fn mention_linked_pages(
    e: &Element,
    m_start: usize,
    m_end: usize,
    aligned_words: &[(usize, usize, Rect)],
    links: &[Link],
) -> Vec<u32> {
    if links.is_empty() {
        return Vec::new();
    }
    let mut pages = Vec::new();
    if !aligned_words.is_empty() {
        for &(ws, we, wrect) in aligned_words {
            if ws < m_end && m_start < we {
                for l in links {
                    if let Some(p) = l.page
                        && rect_matches_link(&wrect, &l.rect)
                        && !pages.contains(&p)
                    {
                        pages.push(p);
                    }
                }
            }
        }
        return pages;
    }
    // Synthetic elements without source word boxes only inherit a link when the
    // mention spans essentially the entire element text (never across a multi-clause paragraph).
    if e.words.is_empty() {
        let trimmed = e.text.trim();
        if !trimmed.is_empty() && m_end.saturating_sub(m_start) + 2 >= trimmed.len() {
            for l in links {
                if let Some(p) = l.page
                    && rect_matches_link(&e.bbox, &l.rect)
                    && !pages.contains(&p)
                {
                    pages.push(p);
                }
            }
        }
    }
    pages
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
    /// Normalized lowercase label key(s), e.g. "section 1.2", "1.2", "exhibit a-1", "a.1".
    keys: Vec<String>,
    /// Scope tokens from ancestors (e.g. "exhibit a-1", "commercial property", "appendix a").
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

    // Handle "§ 4.2 Title" where the section symbol is a separate leading token.
    let first_raw = words[0];
    if !first_raw.is_empty() && first_raw.chars().all(|c| c == '§') && words.len() >= 2 {
        let id_tok = trim_id_token(words[1]).to_ascii_lowercase();
        if !id_tok.is_empty() && id_tok.len() <= 20 {
            keys.push(format!("section {id_tok}"));
            keys.push(id_tok);
        }
    } else {
        let first_clean = trim_id_token(first_raw.trim_start_matches(['(', '§']));
        let lower_first = first_clean.to_ascii_lowercase();

        // Named divisions: "Exhibit A-1", "Appendix A", "Article II", "Section 1.2",
        // "Schedule B-12", "Chapter 3", "Part One", "Rule 12(b)(6)"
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
            let id_tok = trim_id_token(words[1]).to_ascii_lowercase();
            if !id_tok.is_empty() && id_tok.len() <= 20 {
                keys.push(format!("{lower_first} {id_tok}"));
                keys.push(id_tok);
            }
        } else if !first_clean.is_empty()
            && first_clean.len() <= 20
            && (first_clean.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                || (first_clean.len() == 1 && first_clean.bytes().all(|b| b.is_ascii_alphabetic()))
                || (first_clean.contains('.')
                    && first_clean
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'(' || b == b')')))
        {
            keys.push(first_clean.to_ascii_lowercase());
        }
    }

    // Also index normalized full title (for references like "Exclusions" or "Commercial Property")
    let nk = norm_key(trimmed);
    if nk.len() >= 4 {
        keys.push(nk);
    }
    let ns = norm_scope(trimmed);
    if ns.len() >= 4 && !keys.contains(&ns) {
        keys.push(ns);
    }
    keys
}

/// Extract a leading parenthesized sub-clause marker like `"(b)"` or `"(3)"` from a heading title.
fn leading_paren_subclause(title: &str) -> Option<String> {
    let tok = title.split_whitespace().next()?;
    let tok = tok.trim_end_matches(['.', ':', ',', '—', '–', '-']);
    if tok.starts_with('(')
        && tok.ends_with(')')
        && tok.len() >= 3
        && tok.len() <= 6
        && tok[1..tok.len() - 1]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric())
    {
        Some(tok.to_ascii_lowercase())
    } else {
        None
    }
}

fn index_targets(elements: &[Element], hierarchy: &Hierarchy) -> Vec<IndexedTarget> {
    let mut targets = Vec::new();
    let order_to_title: HashMap<u32, &str> = hierarchy
        .nodes
        .iter()
        .map(|n| (n.order, n.title.as_str()))
        .collect();
    let mut order_to_keys: HashMap<u32, Vec<String>> = HashMap::new();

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
        // Composite path key from immediate parent counter + self counter
        // (e.g. parent "A. COVERAGE" + self "1. Covered Buildings" -> "a.1",
        // or parent "Rule 12" + self "(b) How to Present" -> "rule 12(b)", "12(b)")
        if let Some(&par_ord) = node.ancestor_orders.last() {
            if let Some(par_title) = order_to_title.get(&par_ord) {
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
            if let Some(sub) = leading_paren_subclause(&node.title)
                && let Some(parent_keys) = order_to_keys.get(&par_ord)
            {
                for pk in parent_keys {
                    if pk.len() <= 24 && pk.chars().any(|c| c.is_ascii_digit()) {
                        let comp = format!("{pk}{sub}");
                        if !keys.contains(&comp) {
                            keys.push(comp);
                        }
                    }
                }
            }
        }
        order_to_keys.insert(node.order, keys.clone());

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
    /// Optional explicit keyword-qualified key (e.g. `"rule 12"` alongside bare `"12"`).
    qualified_key: Option<String>,
    /// Nested parenthesized sub-clause components (e.g. `["(b)", "(6)"]`).
    subclauses: Vec<String>,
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

fn parse_subclauses(raw: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = raw;
    while let Some(open) = rest.find('(') {
        let Some(close) = rest[open + 1..].find(')') else {
            break;
        };
        let end = open + 1 + close + 1;
        let inner = &rest[open + 1..open + 1 + close];
        // Avoid misreading a 4-digit year like `(2024)` as a sub-clause.
        if inner.len() == 4
            && inner.bytes().all(|b| b.is_ascii_digit())
            && inner
                .parse::<u16>()
                .is_ok_and(|y| (1800..=2100).contains(&y))
        {
            break;
        }
        parts.push(rest[open..end].to_ascii_lowercase());
        rest = &rest[end..];
    }
    parts
}

fn is_valid_scope_id(raw_id: &str) -> bool {
    if raw_id.is_empty() || raw_id.len() > 20 {
        return false;
    }
    // Reject lowercase single-letter articles like `"schedule a meeting"`.
    if raw_id.len() == 1 && raw_id.chars().all(char::is_lowercase) {
        return false;
    }
    true
}

fn extract_mentions(e: &Element) -> Vec<Mention> {
    // Pattern 1: Scoped attachment + section:
    //   "Exhibit A-1, Section 1", "Exhibit A, Section 1", "Appendix A, Section A.1",
    //   "Section 1 of Exhibit A-1", "Section 3.2 of Schedule B-12", "§ 4.2 of Exhibit A-1"
    static SCOPED_BEFORE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(Exhibit|Appendix|Annex|Schedule|Article|Part|Chapter)\s+([A-Z](?:[-.][A-Z0-9]+)*|[0-9]+(?:[-.][A-Z0-9]+)*|[IVXLC]{1,5}(?:[-.][A-Z0-9]+)*)\s*,\s*(?:(?:(Section|Sec\.?|Clause|Rule)\s+)|§+\s*)([A-Z0-9]+(?:\.[0-9]+)*)\b((?:\([A-Za-z0-9]{1,4}\))*)",
        )
        .unwrap()
    });
    static SCOPED_AFTER_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:\b(Section|Sec\.?|Clause|Rule)\s+|§+\s*)([A-Z0-9]+(?:\.[0-9]+)*)\b((?:\([A-Za-z0-9]{1,4}\))*)\s+(?:of|in|under)\s+(Exhibit|Appendix|Annex|Schedule|Article|Part|Chapter)\s+([A-Z](?:[-.][A-Z0-9]+)*|[0-9]+(?:[-.][A-Z0-9]+)*|[IVXLC]{1,5}(?:[-.][A-Z0-9]+)*)\b",
        )
        .unwrap()
    });
    // Pattern 2: Unscoped Section / Article / Chapter / Part / Clause / Rule / §
    // Note: `§` is non-word, so `\b` must NOT precede `§`.
    static SECTION_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:\b(Section|Sec\.?|Article|Art\.?|Chapter|Part|Clause|Rule)\s+|(§+)\s*)([A-Z](?:\.[0-9]+)+|[0-9]+(?:\.[0-9]+)*|[IVXLC]{1,5}|[A-Z])\b((?:\([A-Za-z0-9]{1,4}\))*)",
        )
        .unwrap()
    });
    // Pattern 3: Standalone Attachment ("Exhibit A", "Exhibit A-1", "Schedule B-12", "Appendix C")
    static ATTACH_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(Exhibit|Appendix|Annex|Schedule)\s+([A-Z](?:[-.][A-Z0-9]+)*|[0-9]+(?:[-.][A-Z0-9]+)*|[IVXLC]{1,5}(?:[-.][A-Z0-9]+)*)\b",
        )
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

    for cap in SCOPED_AFTER_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&covered, m.start(), m.end()) {
            continue;
        }
        let scope_id = &cap[5];
        if !is_valid_scope_id(scope_id) {
            continue;
        }
        let key = cap[2].to_ascii_lowercase();
        let subclauses = parse_subclauses(cap.get(3).map_or("", |x| x.as_str()));
        let scope = format!(
            "{} {}",
            cap[4].to_ascii_lowercase(),
            scope_id.to_ascii_lowercase()
        );
        let kw = cap.get(1).map(|x| {
            match x.as_str().to_ascii_lowercase().trim_end_matches('.') {
                "sec" => "section",
                other => other,
            }
            .to_owned()
        });
        let qualified_key = kw.map(|k| format!("{k} {key}"));
        let tail = slice_after(text, m.end(), 20);
        covered.push((m.start(), m.end()));
        mentions.push(Mention {
            start: m.start(),
            end: m.end(),
            text: m.as_str().to_owned(),
            kind: ReferenceKind::Section,
            target_key: key,
            qualified_key,
            subclauses,
            scope_qualifier: Some(scope),
            direction: direction_hint(tail),
        });
    }

    for cap in SCOPED_BEFORE_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        let scope_id = &cap[2];
        if !is_valid_scope_id(scope_id) {
            continue;
        }
        let key = cap[4].to_ascii_lowercase();
        let subclauses = parse_subclauses(cap.get(5).map_or("", |x| x.as_str()));
        let mut end = m.end();
        let raw_sub_len = cap.get(5).map_or(0, |x| x.as_str().len());
        let kept_sub_len: usize = subclauses.iter().map(String::len).sum();
        if kept_sub_len < raw_sub_len {
            end -= raw_sub_len - kept_sub_len;
        }
        if overlaps(&covered, m.start(), end) {
            continue;
        }
        let scope = format!(
            "{} {}",
            cap[1].to_ascii_lowercase(),
            scope_id.to_ascii_lowercase()
        );
        let kw = cap.get(3).map(|x| {
            match x.as_str().to_ascii_lowercase().trim_end_matches('.') {
                "sec" => "section",
                other => other,
            }
            .to_owned()
        });
        let qualified_key = kw.map(|k| format!("{k} {key}"));
        let tail = slice_after(text, end, 20);
        covered.push((m.start(), end));
        mentions.push(Mention {
            start: m.start(),
            end,
            text: text[m.start()..end].to_owned(),
            kind: ReferenceKind::Section,
            target_key: key,
            qualified_key,
            subclauses,
            scope_qualifier: Some(scope),
            direction: direction_hint(tail),
        });
    }

    for cap in ATTACH_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&covered, m.start(), m.end()) {
            continue;
        }
        let scope_id = &cap[2];
        if !is_valid_scope_id(scope_id) {
            continue;
        }
        let key = format!(
            "{} {}",
            cap[1].to_ascii_lowercase(),
            scope_id.to_ascii_lowercase()
        );
        covered.push((m.start(), m.end()));
        mentions.push(Mention {
            start: m.start(),
            end: m.end(),
            text: m.as_str().to_owned(),
            kind: ReferenceKind::Attachment,
            target_key: key,
            qualified_key: None,
            subclauses: Vec::new(),
            scope_qualifier: None,
            direction: None,
        });
    }

    for cap in SECTION_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        let subclauses = parse_subclauses(cap.get(4).map_or("", |x| x.as_str()));
        let mut end = m.end();
        let raw_sub_len = cap.get(4).map_or(0, |x| x.as_str().len());
        let kept_sub_len: usize = subclauses.iter().map(String::len).sum();
        if kept_sub_len < raw_sub_len {
            end -= raw_sub_len - kept_sub_len;
        }
        if overlaps(&covered, m.start(), end) {
            continue;
        }
        let is_symbol = cap.get(2).is_some();
        let raw_word = cap
            .get(1)
            .map(|x| x.as_str())
            .or_else(|| cap.get(2).map(|x| x.as_str()))
            .unwrap_or("Section");
        let word = raw_word.to_ascii_lowercase();
        let id = cap[3].to_ascii_lowercase();
        // Avoid matching "Part a" inside ordinary prose if id is a lowercase article word like "a"
        if id == "a" && cap[3].chars().all(char::is_lowercase) {
            continue;
        }
        let prefix_ctx = slice_before(text, m.start(), 36);
        let starts_upper = raw_word.chars().next().is_some_and(char::is_uppercase);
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
        let tail = slice_after(text, end, 20);
        let canonical = if is_symbol {
            "section"
        } else {
            match word.trim_end_matches('.') {
                "art" => "article",
                "sec" => "section",
                other => other,
            }
        };
        // Check for an explicit preceding uppercase scope like "COMMERCIAL PROPERTY Section B.1"
        let pre_scope = extract_preceding_caps_scope(prefix_ctx);
        covered.push((m.start(), end));
        let (target_key, qualified_key) = if matches!(canonical, "article" | "chapter" | "part") {
            (format!("{canonical} {id}"), None)
        } else {
            (id.clone(), Some(format!("{canonical} {id}")))
        };
        mentions.push(Mention {
            start: m.start(),
            end,
            text: text[m.start()..end].to_owned(),
            kind: ReferenceKind::Section,
            target_key,
            qualified_key,
            subclauses,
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
            qualified_key: None,
            subclauses: Vec::new(),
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
            qualified_key: None,
            subclauses: Vec::new(),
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
                qualified_key: None,
                subclauses: Vec::new(),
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
        Some(norm_scope(&phrase))
    } else {
        None
    }
}

fn scope_matches(target: &IndexedTarget, scope: &str) -> bool {
    let scope_ns = norm_scope(scope);
    target
        .scope_keys
        .iter()
        .any(|sk| sk == scope || norm_scope(sk) == scope_ns)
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
    let page_links: HashMap<u32, &[Link]> = input
        .pages
        .iter()
        .map(|p| (p.number, p.links.as_slice()))
        .collect();
    let page_words: HashMap<u32, &[Word]> = input
        .pages
        .iter()
        .map(|p| (p.number, p.words.as_slice()))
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
        let links = page_links.get(&e.page).copied().unwrap_or(&[]);
        let aligned_words = if !links.is_empty() && !e.words.is_empty() {
            let pw = page_words.get(&e.page).copied().unwrap_or(&[]);
            align_words_to_text(&e.text, &e.words, pw)
        } else {
            Vec::new()
        };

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
                            parent_only: false,
                            requested_subclause: None,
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
                        parent_only: false,
                        requested_subclause: None,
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
                    alternatives: Vec::new(),
                    link_conflict: false,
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
                        parent_only: false,
                        requested_subclause: None,
                    })
                    .collect();
                let mut kind = ReferenceKind::Footnote;
                if resolved.is_empty() {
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
                                parent_only: false,
                                requested_subclause: None,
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
                    alternatives: Vec::new(),
                    link_conflict: false,
                });
                continue;
            }

            // Section, Attachment, Figure, Table resolution
            let linked_pages = mention_linked_pages(e, m.start, m.end, &aligned_words, links);

            // Try matching the deepest requested sub-clause chain first; fall back to
            // governing parent only while explicitly marking `parent_only: true`.
            let full_subclause: String = m.subclauses.concat();
            let mut chosen_depth = 0usize;
            let mut matched_targets: Vec<&IndexedTarget> = Vec::new();
            let mut matched_link_outside_scope: Vec<&IndexedTarget> = Vec::new();

            for depth in (0..=m.subclauses.len()).rev() {
                let prefix_sub: String = m.subclauses[..depth].concat();
                let key_to_match = format!("{}{prefix_sub}", m.target_key);
                let qual_to_match = m
                    .qualified_key
                    .as_ref()
                    .map(|qk| format!("{qk}{prefix_sub}"));

                let mut in_scope_hits = Vec::new();
                let mut out_scope_link_hits = Vec::new();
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
                    if !kind_ok {
                        continue;
                    }
                    let key_hit = t.keys.iter().any(|k| {
                        k == &key_to_match || qual_to_match.as_deref().is_some_and(|qk| k == qk)
                    });
                    if !key_hit {
                        continue;
                    }
                    if let Some(ref scope) = m.scope_qualifier {
                        if scope_matches(t, scope) {
                            in_scope_hits.push(t);
                        } else if linked_pages.contains(&t.page) {
                            out_scope_link_hits.push(t);
                        }
                    } else {
                        in_scope_hits.push(t);
                    }
                }
                if !in_scope_hits.is_empty() || !out_scope_link_hits.is_empty() {
                    chosen_depth = depth;
                    matched_targets = in_scope_hits;
                    matched_link_outside_scope = out_scope_link_hits;
                    break;
                }
            }

            let parent_only = !m.subclauses.is_empty() && chosen_depth < m.subclauses.len();
            let requested_subclause = parent_only.then(|| full_subclause.clone());
            let missing_sub_note = if parent_only {
                let rem: String = m.subclauses[chosen_depth..].concat();
                Some(format!(
                    "governing parent only; sub-clause '{rem}' not separately headed"
                ))
            } else {
                None
            };
            let prefix_sub: String = m.subclauses[..chosen_depth].concat();
            let qual_to_match = m
                .qualified_key
                .as_ref()
                .map(|qk| format!("{qk}{prefix_sub}"));

            struct ScoredCand<'a> {
                total: f32,
                non_link: f32,
                has_link: bool,
                target: &'a IndexedTarget,
                reason: String,
                non_link_reason: String,
            }

            let mut scored: Vec<ScoredCand<'_>> = Vec::with_capacity(matched_targets.len());
            for t in matched_targets {
                let mut non_link = 20.0_f32;
                let mut why_non_link: Vec<String> = Vec::new();
                if m.scope_qualifier.is_some() {
                    non_link += 40.0;
                    why_non_link.push("explicit scope match".into());
                }
                if qual_to_match
                    .as_deref()
                    .is_some_and(|qk| t.keys.iter().any(|k| k == qk))
                {
                    non_link += 15.0;
                }
                let shared = gov_orders
                    .iter()
                    .zip(&t.chain_orders)
                    .take_while(|(a, b)| a == b)
                    .count();
                if shared > 0 {
                    non_link += (shared as f32) * 18.0;
                    why_non_link.push("same governing section subtree".into());
                }
                if let Some(dir) = m.direction {
                    let matches_dir = match dir {
                        Direction::Above => t.order < e.order,
                        Direction::Below => t.order > e.order,
                    };
                    if matches_dir {
                        non_link += 16.0;
                        why_non_link.push("matches direction qualifier".into());
                    } else {
                        non_link -= 20.0;
                    }
                }
                if t.kind == m.kind {
                    non_link += 5.0;
                }
                if m.scope_qualifier.is_none() {
                    let page_dist = e.page.abs_diff(t.page) as f32;
                    non_link -= (page_dist * 0.05).min(4.0);
                }

                let has_link = linked_pages.contains(&t.page);
                let total = if has_link { non_link + 50.0 } else { non_link };
                let mut why = why_non_link.clone();
                if has_link {
                    why.insert(0, "PDF internal link on mention".into());
                }
                if let Some(ref note) = missing_sub_note {
                    why.push(note.clone());
                }
                let reason = if why.is_empty() {
                    "unique label match".into()
                } else {
                    why.join(", ")
                };
                let non_link_reason = if why_non_link.is_empty() {
                    "textual label match".into()
                } else {
                    why_non_link.join(", ")
                };
                scored.push(ScoredCand {
                    total,
                    non_link,
                    has_link,
                    target: t,
                    reason,
                    non_link_reason,
                });
            }
            scored.sort_by(|a, b| b.total.total_cmp(&a.total));

            let mut alternatives: Vec<ReferenceTarget> = Vec::new();
            let mut link_conflict = false;

            // Explicit textual scope vs direct PDF link pointing to a different scope:
            // preserve both sides as Ambiguous so the disagreement is never silently collapsed.
            let (status, resolved) = if !matched_link_outside_scope.is_empty() && !scored.is_empty()
            {
                link_conflict = true;
                let mut kept = Vec::new();
                let best_scope = &scored[0];
                kept.push(ReferenceTarget {
                    element_order: Some(best_scope.target.order),
                    element_id: Some(best_scope.target.id.clone()),
                    page: best_scope.target.page,
                    printed_folio: None,
                    title: Some(best_scope.target.title.clone()),
                    path: best_scope.target.path.clone(),
                    confidence: 0.5,
                    reason: format!(
                        "{} (conflicts with PDF internal link on mention)",
                        best_scope.reason
                    ),
                    parent_only,
                    requested_subclause: requested_subclause.clone(),
                });
                for t in matched_link_outside_scope.into_iter().take(2) {
                    let mut reason =
                        "PDF internal link on mention (conflicts with explicit scope qualifier)"
                            .to_owned();
                    if let Some(ref note) = missing_sub_note {
                        reason.push_str(", ");
                        reason.push_str(note);
                    }
                    kept.push(ReferenceTarget {
                        element_order: Some(t.order),
                        element_id: Some(t.id.clone()),
                        page: t.page,
                        printed_folio: None,
                        title: Some(t.title.clone()),
                        path: t.path.clone(),
                        confidence: 0.5,
                        reason,
                        parent_only,
                        requested_subclause: requested_subclause.clone(),
                    });
                }
                (ReferenceStatus::Ambiguous, kept)
            } else if scored.is_empty() {
                (ReferenceStatus::Missing, Vec::new())
            } else if scored.len() == 1 || scored[0].total - scored[1].total >= 10.0 {
                let best = &scored[0];
                let mut best_reason = best.reason.clone();
                // Check if the direct PDF link overrode a stronger non-link (local-scope) candidate.
                if best.has_link
                    && let Some(local_best) = scored
                        .iter()
                        .skip(1)
                        .max_by(|a, b| a.non_link.total_cmp(&b.non_link))
                    && local_best.non_link > best.non_link + 4.0
                {
                    link_conflict = true;
                    best_reason = format!("{best_reason} (overrides local section scope)");
                    alternatives.push(ReferenceTarget {
                        element_order: Some(local_best.target.order),
                        element_id: Some(local_best.target.id.clone()),
                        page: local_best.target.page,
                        printed_folio: None,
                        title: Some(local_best.target.title.clone()),
                        path: local_best.target.path.clone(),
                        confidence: 0.45,
                        reason: format!("disagrees with PDF link: {}", local_best.non_link_reason),
                        parent_only,
                        requested_subclause: requested_subclause.clone(),
                    });
                }
                let margin = if scored.len() >= 2 {
                    best.total - scored[1].total
                } else {
                    30.0
                };
                let mut conf = (1.0_f32 / (1.0 + (-margin / 10.0).exp())).clamp(0.55, 0.99);
                if link_conflict {
                    conf = conf.min(0.85);
                }
                if parent_only {
                    conf = conf.min(0.88);
                }
                (
                    ReferenceStatus::Resolved,
                    vec![ReferenceTarget {
                        element_order: Some(best.target.order),
                        element_id: Some(best.target.id.clone()),
                        page: best.target.page,
                        printed_folio: None,
                        title: Some(best.target.title.clone()),
                        path: best.target.path.clone(),
                        confidence: (conf * 1000.0).round() / 1000.0,
                        reason: best_reason,
                        parent_only,
                        requested_subclause,
                    }],
                )
            } else {
                // Conflicting targets within margin: preserve ALL plausible candidates!
                let top = scored[0].total;
                let kept: Vec<ReferenceTarget> = scored
                    .iter()
                    .filter(|c| top - c.total < 10.0)
                    .take(4)
                    .map(|c| ReferenceTarget {
                        element_order: Some(c.target.order),
                        element_id: Some(c.target.id.clone()),
                        page: c.target.page,
                        printed_folio: None,
                        title: Some(c.target.title.clone()),
                        path: c.target.path.clone(),
                        confidence: 0.5,
                        reason: format!("conflicting candidate: {}", c.reason),
                        parent_only,
                        requested_subclause: requested_subclause.clone(),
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
                alternatives,
                link_conflict,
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

    fn word(text: &str, x: f32, y: f32, w: f32, hyphen: bool) -> Word {
        Word {
            text: text.to_owned(),
            bbox: Rect::new(x, y, w, 10.0),
            size: 10.0,
            hyphen,
            ..Default::default()
        }
    }

    #[test]
    fn attributes_links_per_mention_across_neighbors_hyphens_and_edits() {
        let mut input = make_input(3);
        // Paragraph words on page 1: "See Section 1. Compare Exhibit B."
        // With a hyphen-repaired line wrap on a second paragraph: "NOTE: See Section 1."
        // built from source words ["See", "Sec-", "tion", "1."].
        input.pages[0].words = vec![
            word("See", 54.0, 100.0, 20.0, false),
            word("Section", 78.0, 100.0, 38.0, false),
            word("1.", 120.0, 100.0, 10.0, false),
            word("Compare", 136.0, 100.0, 44.0, false),
            word("Exhibit", 184.0, 100.0, 36.0, false),
            word("B.", 224.0, 100.0, 12.0, false),
            // Paragraph 2 (hyphen-repaired across line wrap, plus edited prefix "NOTE: ")
            word("See", 54.0, 140.0, 20.0, false),
            word("Sec-", 480.0, 140.0, 22.0, true),
            word("tion", 54.0, 154.0, 20.0, false),
            word("1.", 78.0, 154.0, 10.0, false),
        ];
        // Link 1 covers ONLY "Exhibit B." (neighbor of "Section 1." in paragraph 1) -> page 3.
        // Link 2 covers ONLY "tion 1." on line 2 of paragraph 2 (direct conflicting link) -> page 3.
        input.pages[0].links = vec![
            Link {
                rect: Rect::new(182.0, 98.0, 56.0, 14.0),
                uri: None,
                page: Some(3),
            },
            Link {
                rect: Rect::new(52.0, 152.0, 38.0, 14.0),
                uri: None,
                page: Some(3),
            },
        ];

        let mut p1 = el(
            "p1",
            1,
            1,
            Role::Paragraph,
            "See Section 1. Compare Exhibit B.",
            10.0,
            false,
        );
        p1.words = vec![0, 1, 2, 3, 4, 5];

        let mut p2 = el(
            "p2",
            1,
            2,
            Role::Paragraph,
            "NOTE: See Section 1.",
            10.0,
            false,
        );
        p2.words = vec![6, 7, 8, 9];

        let mut elems = vec![
            el("h_ex_a", 1, 0, Role::Heading, "Exhibit A", 14.0, true),
            p1,
            p2,
            el(
                "h_s1_a",
                1,
                3,
                Role::Heading,
                "Section 1. Coverage",
                12.0,
                true,
            ),
            el("h_ex_b", 3, 4, Role::Heading, "Exhibit B", 14.0, true),
            el(
                "h_s1_b",
                3,
                5,
                Role::Heading,
                "Section 1. Exclusions",
                12.0,
                true,
            ),
        ];
        let h = hierarchy::resolve(&input, &mut elems, None);
        let refs = resolve(&input, &elems, &h);

        // Paragraph 1: "Section 1" must NOT inherit the neighbor link on "Exhibit B".
        let r_neighbor = refs
            .iter()
            .find(|r| r.source_id == "p1" && r.mention == "Section 1")
            .unwrap();
        assert_eq!(r_neighbor.status, ReferenceStatus::Resolved);
        assert_eq!(r_neighbor.targets[0].element_id.as_deref(), Some("h_s1_a"));
        assert_eq!(r_neighbor.targets[0].page, 1);
        assert!(!r_neighbor.link_conflict);

        // Paragraph 1: "Exhibit B" itself receives the link and resolves to Exhibit B on page 3.
        let r_ex_b = refs
            .iter()
            .find(|r| r.source_id == "p1" && r.mention == "Exhibit B")
            .unwrap();
        assert_eq!(r_ex_b.targets[0].element_id.as_deref(), Some("h_ex_b"));

        // Paragraph 2: Direct link on hyphen-repaired, line-wrapped, edited mention resolves to p.3
        // AND keeps the overridden local-scope candidate inspectable in `alternatives`.
        let r_direct = refs
            .iter()
            .find(|r| r.source_id == "p2" && r.mention == "Section 1")
            .unwrap();
        assert_eq!(r_direct.status, ReferenceStatus::Resolved);
        assert_eq!(r_direct.targets[0].element_id.as_deref(), Some("h_s1_b"));
        assert_eq!(r_direct.targets[0].page, 3);
        assert!(r_direct.link_conflict);
        assert_eq!(r_direct.alternatives.len(), 1);
        assert_eq!(
            r_direct.alternatives[0].element_id.as_deref(),
            Some("h_s1_a")
        );
    }

    #[test]
    fn resolves_hyphenated_scopes_section_symbols_and_nested_subclauses() {
        let input = make_input(4);
        let mut elems = vec![
            el("h_inst", 1, 0, Role::Heading, "Instructions", 14.0, true),
            el(
                "p_refs",
                1,
                1,
                Role::Paragraph,
                "See Section 1 of Exhibit A, Section 1 of Exhibit A-1, Exhibit A-1, Section 1, \
                 Section 3.2 of Schedule B-12, Section 1 of Exhibit A-2, § 4.2, Rule 12(b)(6), \
                 and Section 2.1(a)(3).",
                10.0,
                false,
            ),
            el("h_ex_a", 2, 2, Role::Heading, "Exhibit A", 14.0, true),
            el(
                "h_s1_a",
                2,
                3,
                Role::Heading,
                "Section 1. Coverage",
                12.0,
                true,
            ),
            el("h_ex_a1", 3, 4, Role::Heading, "Exhibit A-1", 14.0, true),
            el(
                "h_s1_a1",
                3,
                5,
                Role::Heading,
                "Section 1. Exclusions",
                12.0,
                true,
            ),
            el("h_sch", 3, 6, Role::Heading, "Schedule B-12", 14.0, true),
            el(
                "h_s32",
                3,
                7,
                Role::Heading,
                "Section 3.2. Fees",
                12.0,
                true,
            ),
            el(
                "h_sym",
                4,
                8,
                Role::Heading,
                "§ 4.2 Limitation of Liability",
                12.0,
                true,
            ),
            el(
                "h_r12",
                4,
                9,
                Role::Heading,
                "Rule 12. Defenses and Objections",
                12.0,
                true,
            ),
            el(
                "h_21",
                4,
                10,
                Role::Heading,
                "Section 2.1. Procedures",
                12.0,
                true,
            ),
            el("h_21a", 4, 11, Role::Heading, "(a) Filing", 11.0, true),
            el("h_21a1", 4, 12, Role::Heading, "(1) Notice", 10.5, true),
            el("h_21a3", 4, 13, Role::Heading, "(3) Timing", 10.5, true),
        ];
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

        assert_eq!(
            find_ref("Section 1 of Exhibit A").targets[0]
                .element_id
                .as_deref(),
            Some("h_s1_a")
        );
        assert_eq!(
            find_ref("Section 1 of Exhibit A-1").targets[0]
                .element_id
                .as_deref(),
            Some("h_s1_a1")
        );
        assert_eq!(
            find_ref("Exhibit A-1, Section 1").targets[0]
                .element_id
                .as_deref(),
            Some("h_s1_a1")
        );
        assert_eq!(
            find_ref("Section 3.2 of Schedule B-12").targets[0]
                .element_id
                .as_deref(),
            Some("h_s32")
        );
        // Absent hyphenated scope must stay Missing — never collapse to Exhibit A.
        let absent = find_ref("Section 1 of Exhibit A-2");
        assert_eq!(absent.status, ReferenceStatus::Missing);
        assert!(absent.targets.is_empty());

        // § 4.2 resolves cleanly without \b breaking on §.
        let sym = find_ref("§ 4.2");
        assert_eq!(sym.status, ReferenceStatus::Resolved);
        assert_eq!(sym.targets[0].element_id.as_deref(), Some("h_sym"));

        // Rule 12(b)(6): sub-clause not separately headed -> resolves to governing parent with parent_only=true.
        let r12 = find_ref("Rule 12(b)(6)");
        assert_eq!(r12.status, ReferenceStatus::Resolved);
        assert_eq!(r12.targets[0].element_id.as_deref(), Some("h_r12"));
        assert!(r12.targets[0].parent_only);
        assert_eq!(
            r12.targets[0].requested_subclause.as_deref(),
            Some("(b)(6)")
        );

        // Section 2.1(a)(3): child headings exist -> exact child target with parent_only=false.
        let s21 = find_ref("Section 2.1(a)(3)");
        assert_eq!(s21.status, ReferenceStatus::Resolved);
        assert_eq!(s21.targets[0].element_id.as_deref(), Some("h_21a3"));
        assert!(!s21.targets[0].parent_only);
        assert_eq!(s21.targets[0].requested_subclause, None);
    }
}
