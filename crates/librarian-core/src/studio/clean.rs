//! Make narrowly addressed choices from evidence that already exists on disk.
//! A model never supplies text, filenames, block IDs, offsets or commands.
use super::{Change, EditError, SourceMap, disagreements, variants};
use crate::layout::{PageInput, Role};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

mod align;
mod binding;
mod plausible;
pub use plausible::Usage;

const EDITED: &str = "edited block";
const UNALIGNED: &str = "uncertain text alignment";

#[derive(Debug, Clone, Copy, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Document,
    AlternativeOcr,
    English,
    /// A damaged short token or word break supported by this document. Manual only.
    Recovery,
}

#[derive(Debug, Clone, Serialize, JsonSchema, PartialEq)]
pub struct Question {
    pub page: u32,
    pub block: String,
    pub words: Vec<u32>,
    pub other_words: Vec<u32>,
    /// UTF-8 byte offset in the selected block on the input revision.
    pub offset: usize,
    pub current: String,
    pub alternative: String,
    pub left: String,
    pub right: String,
    pub source: SourceKind,
    pub reason: &'static str,
    pub support: u32,
    /// Surface for human assessment even when a model prefers the alternative.
    pub review: bool,
    /// Bookmark identity before sibling edits and page margin checks.
    #[serde(skip)]
    base: Option<Box<Question>>,
}

impl Question {
    /// Serialize this, not the question itself, to key a lasting bookmark.
    /// Accepting a sibling shifts the offset and context but not the identity.
    /// A stricter margin check can change the reason and require review.
    pub fn identity(&self) -> &Self {
        self.base.as_deref().unwrap_or(self)
    }
}

/// An alternative that the current text of an edited block already contains.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Settled {
    pub page: u32,
    pub block: String,
    pub words: Vec<u32>,
    pub other_words: Vec<u32>,
    /// UTF-8 byte offset of the alternative on the input revision.
    pub offset: usize,
    /// The immutable source reading that was replaced.
    pub current: String,
    pub alternative: String,
    pub source: SourceKind,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Unresolved {
    pub page: u32,
    pub block: Option<String>,
    pub words: Vec<u32>,
    pub other_words: Vec<u32>,
    pub current: String,
    pub alternative: String,
    pub reason: &'static str,
}

#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct Plan {
    pub questions: Vec<Question>,
    pub unresolved: Vec<Unresolved>,
    /// Accepted alternatives from every source, in edited blocks that still align.
    pub settled: Vec<Settled>,
    /// Missing geometry or an ambiguous correspondence to the text.
    pub unaligned: usize,
    /// Second readings found: the unresolved ones plus the alternative_ocr
    /// entries among questions and settled.
    pub conflicts: usize,
    /// Visible blocks closed to questions. Excludes edited blocks that align.
    pub protected_blocks: usize,
}

fn sensitive(a: &str, b: &str) -> bool {
    let protected = |s: &str| {
        s.chars().any(|c| c.is_numeric() || c.is_uppercase())
            || s.contains(char::REPLACEMENT_CHARACTER)
            || s.contains([
                '@', '/', '\\', '§', '$', '%', '±', '+', '=', '<', '>', '−', '&',
            ])
            || s.trim_matches(|c: char| !c.is_alphabetic())
                .contains(['-', '\u{ad}', '‐', '‑', '–', '\'', '’', '‘', 'ʼ'])
            || s.split(|c: char| !c.is_alphabetic()).any(|word| {
                (!word.is_empty() && word.chars().all(|c| "ivxlcdm".contains(c)))
                    || matches!(
                        word,
                        "zero"
                            | "nought"
                            | "nil"
                            | "one"
                            | "two"
                            | "three"
                            | "four"
                            | "five"
                            | "six"
                            | "seven"
                            | "eight"
                            | "nine"
                            | "ten"
                            | "eleven"
                            | "twelve"
                            | "thirteen"
                            | "fourteen"
                            | "fifteen"
                            | "sixteen"
                            | "seventeen"
                            | "eighteen"
                            | "nineteen"
                            | "twenty"
                            | "thirty"
                            | "forty"
                            | "fifty"
                            | "sixty"
                            | "seventy"
                            | "eighty"
                            | "ninety"
                            | "hundred"
                            | "thousand"
                            | "million"
                            | "billion"
                            | "trillion"
                            | "quadrillion"
                            | "dozen"
                            | "score"
                            | "first"
                            | "second"
                            | "third"
                            | "fourth"
                            | "fifth"
                            | "sixth"
                            | "seventh"
                            | "eighth"
                            | "ninth"
                            | "tenth"
                            | "eleventh"
                            | "twelfth"
                            | "half"
                            | "quarter"
                            | "halves"
                            | "quarters"
                            | "thirds"
                            | "twice"
                            | "once"
                            | "double"
                            | "triple"
                            | "no"
                            | "not"
                            | "none"
                            | "nor"
                            | "only"
                            | "and"
                            | "or"
                            | "never"
                            | "without"
                            | "must"
                            | "shall"
                            | "may"
                            | "can"
                            | "cannot"
                            | "except"
                            | "before"
                            | "after"
                            | "all"
                            | "some"
                            | "is"
                            | "was"
                            | "in"
                            | "on"
                            | "to"
                            | "of"
                            | "unless"
                            | "if"
                            | "neither"
                            | "either"
                            | "both"
                            | "any"
                            | "each"
                            | "every"
                            | "always"
                            | "until"
                            | "will"
                            | "would"
                            | "should"
                            | "could"
                            | "might"
                            | "required"
                            | "permitted"
                            | "prohibited"
                            | "including"
                            | "excluding"
                            | "subject"
                            | "provided"
                            | "otherwise"
                            | "notwithstanding"
                            | "within"
                            | "under"
                            | "over"
                            | "more"
                            | "less"
                            | "than"
                            | "least"
                            | "most"
                            | "minimum"
                            | "maximum"
                            | "solely"
                            | "exclusive"
                            | "inclusive"
                            | "at"
                            | "by"
                            | "from"
                            | "with"
                            | "but"
                            | "however"
                            | "prior"
                            | "later"
                            | "earlier"
                            | "material"
                            | "materially"
                            | "reasonable"
                            | "reasonably"
                            | "substantially"
                    )
                    || word.ends_with("teenth")
                    || word.ends_with("tieth")
                    || word.strip_suffix("th").is_some_and(|n| {
                        matches!(
                            n,
                            "hundred"
                                | "thousand"
                                | "million"
                                | "billion"
                                | "trillion"
                                | "quadrillion"
                        )
                    })
            })
    };
    // Punctuation changes can alter a citation, a list or a sentence boundary.
    let punctuation = |c: &char| !c.is_alphabetic() && !c.is_whitespace();
    a.chars()
        .filter(punctuation)
        .ne(b.chars().filter(punctuation))
        || a.split_whitespace()
            .chain(b.split_whitespace())
            .any(protected)
}

const CONTEXT_CHARS: usize = 72;

fn context(text: &str, start: usize, end: usize) -> (String, String) {
    let prefix = &text[..start];
    let tail = &text[end..];
    let left = prefix
        .char_indices()
        .rev()
        .nth(CONTEXT_CHARS)
        .map_or(prefix, |(i, c)| &prefix[i + c.len_utf8()..]);
    let right = tail
        .char_indices()
        .nth(CONTEXT_CHARS)
        .map_or(tail, |(i, _)| &tail[..i]);
    (left.to_owned(), right.to_owned())
}

fn exclusion(b: &super::Block) -> Option<&'static str> {
    use super::Layer;
    match b.element.role {
        Role::Picture => Some("picture evidence"),
        Role::Table => Some("table"),
        Role::Code => Some("code"),
        _ if b.removed => Some("removed block"),
        _ if b.edited => Some(EDITED),
        Role::Hidden => Some("hidden text"),
        _ => match b.layer {
            Layer::Evidence => Some("source evidence"),
            Layer::Background => Some("background image"),
            Layer::Running => Some("running material"),
            _ => None,
        },
    }
}

// The person's own edit is the only thing keeping this block closed. Every
// other protection still wins, even where exclusion() names the edit first.
fn reopenable(b: &super::Block) -> bool {
    exclusion(b) == Some(EDITED) && b.visible() && b.element.role != Role::Hidden
}

fn source<'a>(map: &'a SourceMap, b: &super::Block) -> Option<&'a PageInput> {
    let number = b.element.page;
    let page = map.input.pages.get(number.checked_sub(1)? as usize)?;
    (page.number == number).then_some(page)
}

// Alternative OCR slots need not belong to the block being aligned.
fn unsupported_reading(map: &SourceMap, page: u32, slots: &[u32], other: &[u32]) -> bool {
    let Some(p) = map.input.pages.get(page.wrapping_sub(1) as usize) else {
        return false;
    };
    slots.iter().chain(other).any(|&id| {
        p.words
            .get(id as usize)
            .is_some_and(crate::layout::Word::lacks_visible_support)
    })
}

// The token in a slot, with its final mark if a line break could drop it.
// Layout's break predicate is private. Reject a competing hyphen at the next
// slot rather than guessing which of two adjacent marks survived.
fn raw_token<'a>(
    page: &'a PageInput,
    b: &super::Block,
    i: usize,
) -> Option<(&'a str, Option<char>)> {
    let words = &b.element.words;
    let w = page.words.get(*words.get(i)? as usize)?;
    let token = w.text.as_str();
    if w.excluded.is_some() || token.is_empty() || token.trim() != token {
        return None;
    }
    let mut chars = token.chars().rev();
    let last = chars.next()?;
    let breakable =
        matches!(last, '-' | '\u{ad}' | '‐' | '‑') && chars.next().is_some_and(char::is_alphabetic);
    if breakable
        && let Some(&next) = words.get(i + 1)
        && page.words.get(next as usize)?.text.starts_with(last)
    {
        return None;
    }
    Some((token, breakable.then_some(last)))
}

// Match one slot at a known offset. Returns its text and the next slot's start.
fn step(
    page: &PageInput,
    b: &super::Block,
    i: usize,
    at: usize,
) -> Option<(std::ops::Range<usize>, usize)> {
    let e = &b.element;
    if i == 0 && e.words.first().copied() == b.marker {
        return Some((0..0, 0));
    }
    let (token, mark) = raw_token(page, b, i)?;
    let more = i + 1 < e.words.len();
    let tail = e.text.get(at..)?;
    if let Some(rest) = tail.strip_prefix(token) {
        let end = at + token.len();
        let next = if more && rest.starts_with([' ', '\n']) {
            end + 1
        // A joined drop capital consumes no separator. The full replay
        // still has to match and offset rejects either fragment on its own.
        } else if !more
            || mark.is_some()
            || (i == 0
                && matches!(token.as_bytes(), [b'A'..=b'Z'])
                && rest.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && page.words.get(e.words[0] as usize)?.bbox.h
                    >= 1.5 * page.words.get(e.words[1] as usize)?.bbox.h)
        {
            end
        } else {
            return None;
        };
        return Some((at..end, next));
    }
    let stem = &token[..token.len() - mark.filter(|_| more)?.len_utf8()];
    let end = at + stem.len();
    tail.starts_with(stem).then_some((at..end, end))
}

// Replay layout::text::compose against the entire block, never searching ahead.
// A joined pair consumes both slots but neither fragment is a standalone choice.
pub(super) fn ranges(map: &SourceMap, b: &super::Block) -> Option<Vec<std::ops::Range<usize>>> {
    let e = &b.element;
    let page = source(map, b)?;
    let mut out = Vec::with_capacity(e.words.len());
    let mut at = 0;
    for i in 0..e.words.len() {
        let (span, next) = step(page, b, i, at)?;
        out.push(span);
        at = next;
    }
    (at == e.text.len()).then_some(out)
}

// Prefer the projected block over its archival copies. Equal-priority claims
// (including duplicate slots in one block) never confer edit authority.
#[derive(Clone, Copy)]
struct Owner {
    visible: bool,
    position: Option<(usize, usize)>,
}

#[derive(Default)]
struct Index {
    owners: HashMap<(u32, u32), Owner>,
    spans: HashMap<usize, Option<Vec<std::ops::Range<usize>>>>,
}

impl Index {
    fn new(map: &SourceMap) -> Self {
        let mut index = Self::default();
        for (block, b) in map.blocks.iter().enumerate() {
            for (i, &slot) in b.element.words.iter().enumerate() {
                let owner = Owner {
                    visible: b.visible(),
                    position: Some((block, i)),
                };
                index
                    .owners
                    .entry((b.element.page, slot))
                    .and_modify(|old| {
                        if old.visible == owner.visible {
                            old.position = None;
                        } else if owner.visible {
                            *old = owner;
                        }
                    })
                    .or_insert(owner);
            }
        }
        index
    }

    fn owner(&self, page: u32, slots: &[u32]) -> Option<(usize, usize)> {
        let position = |id| self.owners.get(&(page, id))?.position;
        let (block, first) = position(*slots.first()?)?;
        slots
            .iter()
            .enumerate()
            .all(|(i, &id)| position(id) == Some((block, first + i)))
            .then_some((block, first))
    }

    fn offset(
        &mut self,
        map: &SourceMap,
        (block, first): (usize, usize),
        count: usize,
        current: &str,
    ) -> Option<usize> {
        let b = &map.blocks[block];
        self.spans
            .entry(block)
            // Only a unique alignment, stored by build, can open an edited block.
            .or_insert_with(|| if b.edited { None } else { ranges(map, b) });
        self.known_offset(map, (block, first), count, current)
    }

    fn known_offset(
        &self,
        map: &SourceMap,
        (block, first): (usize, usize),
        count: usize,
        current: &str,
    ) -> Option<usize> {
        let b = &map.blocks[block];
        let spans = self.spans.get(&block)?.as_ref()?;
        let last = first + count - 1;
        let start = spans[first].start;
        let end = spans[last].end;
        if (first > 0 && !spans[first - 1].is_empty() && spans[first - 1].end == start)
            || spans.get(last + 1).is_some_and(|next| next.start == end)
            || b.element.text.get(start..end)? != current
        {
            return None;
        }
        Some(start)
    }
}

#[derive(Clone, Copy)]
enum Target {
    Open(usize),
    Settled(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Check {
    Standard,
    Centered,
    Spacing,
    PageNumber,
    Detached,
}

struct Candidate {
    page: u32,
    slots: Vec<u32>,
    other_words: Vec<u32>,
    current: String,
    alternative: String,
    reason: &'static str,
    support: u32,
    source: SourceKind,
    check: Check,
    /// Sound geometry and one contiguous owner, whatever the text says.
    located: bool,
    block: Option<usize>,
    target: Result<Target, &'static str>,
}

pub fn plan(map: &SourceMap) -> Plan {
    build(map).0
}

/// A disjoint breakdown of `Plan::unaligned`, in candidate order within each list.
/// Private review evidence only. Deliberately not serializable or debug-printable.
#[derive(Default)]
pub struct AlignmentDiagnostics {
    /// Zero-based positions in the accompanying plan's full unresolved OCR list.
    pub unresolved_indices: Vec<usize>,
    /// Counted non-OCR failures only. These are not additional OCR conflicts.
    pub non_ocr: Vec<AlignmentFailure>,
}

pub struct AlignmentFailure {
    pub source: SourceKind,
    row: Unresolved,
}

impl AlignmentFailure {
    /// Raw evidence for private Review only. Either reading may disclose hidden,
    /// excluded or masked text. Never log, export or send it to a model.
    pub fn review_row(&self) -> &Unresolved {
        &self.row
    }
}

/// Build both results in one pass. Treat indexed OCR rows as private Review
/// evidence too; use only counts outside that boundary.
pub fn plan_with_diagnostics(map: &SourceMap) -> (Plan, AlignmentDiagnostics) {
    let mut diagnostics = AlignmentDiagnostics::default();
    let (plan, _) = build_inner(map, Some(&mut diagnostics));
    (plan, diagnostics)
}

fn build(map: &SourceMap) -> (Plan, Index) {
    build_inner(map, None)
}

// The index keeps the alignments of reopened blocks for changes to recheck.
fn build_inner(
    map: &SourceMap,
    mut diagnostics: Option<&mut AlignmentDiagnostics>,
) -> (Plan, Index) {
    let mut result = Plan::default();
    let mut index = Index::new(map);
    let mut used = HashSet::new();
    let mut candidates: Vec<Candidate> = Vec::new();
    // Edited block -> first position in the block and candidate number. An
    // edited block can only be aligned once all its alternatives are known.
    let mut waiting: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    let mut offer = |page: u32,
                     slots: Vec<u32>,
                     other_words: Vec<u32>,
                     current: String,
                     alternative: String,
                     reason: &'static str,
                     support: u32,
                     source: SourceKind,
                     aligned: bool,
                     check: Check| {
        // Check both readings before reserving slots or recording diagnostics.
        if unsupported_reading(map, page, &slots, &other_words) {
            return;
        }
        let owner = index.owner(page, &slots);
        // Page numbers over a damaged token are existing OCR conflicts.
        // Even an ambiguous owner must leave a diagnostic for the reviewer.
        if matches!(check, Check::Spacing | Check::Detached)
            && !owner.is_some_and(|(i, _)| {
                let b = &map.blocks[i];
                exclusion(b).is_none() || reopenable(b)
            })
        {
            return;
        }
        let block = slots.first().and_then(|&first| {
            let lookup = |id| index.owners.get(&(page, id))?.position.map(|p| p.0);
            let i = lookup(first)?;
            slots.iter().all(|&id| lookup(id) == Some(i)).then_some(i)
        });
        let target = (|| -> Result<Option<usize>, &'static str> {
            let Some(i) = block else {
                return Err("missing, ambiguous or split source block");
            };
            let b = &map.blocks[i];
            let reopen = reopenable(b);
            if let Some(reason) = exclusion(b).filter(|_| !reopen) {
                return Err(reason);
            }
            let position = owner.ok_or("noncontiguous source slots")?;
            if !aligned {
                return Err("uncertain text geometry");
            }
            if current == alternative || current.trim().is_empty() || alternative.trim().is_empty()
            {
                return Err("empty or identical reading");
            }
            if current.len() > 128 || alternative.len() > 128 {
                return Err("reading too long");
            }
            if current
                .chars()
                .chain(alternative.chars())
                .any(char::is_control)
            {
                return Err("control character in reading");
            }
            if slots.iter().any(|&s| used.contains(&(page, s))) {
                return Err("overlapping choice");
            }
            if reopen {
                return Ok(None);
            }
            index
                .offset(map, position, slots.len(), &current)
                .map(Some)
                .ok_or(UNALIGNED)
        })();
        // A detached number has no standing on its own. Do not displace
        // an earlier choice or offer it for an uncertain source anchor.
        if check == Check::Detached && target.is_err() {
            return;
        }
        if source == SourceKind::AlternativeOcr {
            result.conflicts += 1;
        }
        // Reserve even unresolved OCR slots against weaker document suggestions.
        if source == SourceKind::AlternativeOcr || target.is_ok() {
            used.extend(slots.iter().map(|&s| (page, s)));
        }
        let target = match target {
            Ok(Some(offset)) => Ok(Target::Open(offset)),
            Ok(None) => {
                if let Some((block, first)) = owner {
                    let run = (first, candidates.len());
                    waiting.entry(block).or_default().push(run);
                }
                Err(EDITED)
            }
            Err(reason) => Err(reason),
        };
        candidates.push(Candidate {
            page,
            slots,
            other_words,
            current,
            alternative,
            reason,
            support,
            source,
            check,
            located: aligned && owner.is_some(),
            block,
            target,
        });
    };
    let mut missing = Vec::new();
    let mut uncertain = BTreeMap::new();
    for line in super::contents::locators::lines(map) {
        if line.page.words[line.slot as usize]
            .text
            .contains(char::is_numeric)
        {
            uncertain.insert((line.page.number, line.slot), line);
        } else {
            missing.push(line);
        }
    }
    // This second reading must remain addressable after manual choices.
    // Use the immutable print and conflict slots, never the inferred title.
    let terminals: BTreeMap<_, _> = super::contents::locators::checked_numbers(map)
        .map(|line| ((line.page.number, line.slot), line))
        .collect();
    let references: BTreeMap<_, _> = super::contents::locators::index_lines(map)
        .map(|(line, expected)| ((line.page.number, line.slot), (line, expected)))
        .collect();
    for (page, readings) in disagreements::collect(&map.input) {
        for d in readings {
            if let ([last], [other]) = (d.active.as_slice(), d.displaced.as_slice())
                && let Some(line) = terminals.get(&(page, *last))
                && let Some(slots) = line.terminal_over(*other)
            {
                // If OCR read two fragments as a whole, replace both or
                // neither. The same ownership and offset checks apply.
                let current = slots
                    .iter()
                    .map(|&i| line.page.words[i as usize].text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                offer(
                    page,
                    slots.to_vec(),
                    d.displaced,
                    current,
                    d.alternative,
                    "Check the page number at the end of this contents entry",
                    0,
                    SourceKind::AlternativeOcr,
                    true,
                    Check::PageNumber,
                );
                continue;
            }
            // A number occupying a single old slot can have a taller OCR box.
            // Leave merged words and ambiguous matches in unresolved evidence.
            let locator = match (d.active.as_slice(), d.displaced.as_slice()) {
                ([slot], [other]) if !d.aligned && !d.spacing => {
                    let key = (page, *slot);
                    if uncertain.get(&key).is_some_and(|l| l.number_over(*other)) {
                        Some("Check the page number at the end of this contents entry")
                    } else if references
                        .get(&key)
                        .is_some_and(|(l, expected)| l.index_number_over(*other, &expected.rival))
                    {
                        Some("Check this index reference against the printed page")
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let (reason, check) = if let Some(reason) = locator {
                (reason, Check::PageNumber)
            } else if d.centered {
                (
                    "Compare the centered OCR reading with the print",
                    Check::Centered,
                )
            } else if d.spacing {
                ("OCR word spacing", Check::Spacing)
            } else {
                ("second reading", Check::Standard)
            };
            offer(
                page,
                d.active,
                d.displaced,
                d.current,
                d.alternative,
                reason,
                0,
                SourceKind::AlternativeOcr,
                d.aligned || d.centered || locator.is_some(),
                check,
            );
        }
    }

    // A split with an attested whole word owns both slots. Ranking a
    // fragment as a misspelling could otherwise invent a second word.
    for v in super::spelling::recovery(map) {
        offer(
            v.page,
            v.words,
            vec![],
            v.current,
            v.rival,
            v.reason,
            v.support,
            SourceKind::Recovery,
            true,
            Check::Standard,
        );
    }
    for v in variants::suggest(&map.input) {
        let w = &map.input.pages[v.page as usize - 1].words[v.word as usize];
        offer(
            v.page,
            vec![v.word],
            vec![],
            w.text.clone(),
            v.candidate,
            v.reason,
            v.support,
            SourceKind::Document,
            true,
            Check::Standard,
        );
    }
    for v in super::spelling::suggest(&map.input) {
        let w = &map.input.pages[v.page as usize - 1].words[v.word as usize];
        offer(
            v.page,
            vec![v.word],
            vec![],
            w.text.clone(),
            v.candidate,
            v.reason,
            v.support,
            SourceKind::English,
            true,
            Check::Standard,
        );
    }

    // Existing questions keep priority and bookmark identity. Attach
    // a new reading to the existing last word, never an empty span.
    for (line, other) in super::contents::locators::choices(missing) {
        let current = &line.page.words[line.slot as usize].text;
        let number = &line.page.words[other as usize].text;
        offer(
            line.page.number,
            vec![line.slot],
            vec![other],
            current.clone(),
            format!("{current} {number}"),
            "Check the page number beside this contents entry",
            0,
            SourceKind::AlternativeOcr,
            true,
            Check::Detached,
        );
    }

    let mut traces = HashMap::new();
    for (block, mut runs) in waiting {
        runs.sort_unstable();
        let siblings: Vec<_> = runs
            .iter()
            .map(|&(first, i)| {
                let c = &candidates[i];
                align::Run {
                    first,
                    count: c.slots.len(),
                    current: &c.current,
                    alternative: &c.alternative,
                }
            })
            .collect();
        let Some(mut trace) = align::align(map, &map.blocks[block], &siblings) else {
            continue;
        };
        let spans = std::mem::take(&mut trace.spans);
        index.spans.insert(block, Some(spans));
        for (&(first, i), &applied) in runs.iter().zip(&trace.applied) {
            let c = &mut candidates[i];
            c.target = match applied {
                Some(offset) => Ok(Target::Settled(offset)),
                None => index
                    .offset(map, (block, first), c.slots.len(), &c.current)
                    .map(Target::Open)
                    .ok_or(UNALIGNED),
            };
        }
        traces.insert(block, trace);
    }
    result.protected_blocks = map
        .blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| b.visible() && exclusion(b).is_some() && !traces.contains_key(i))
        .count();

    let obscured = binding::obscured(map, &index, &candidates);
    for c in candidates {
        let block = c.block.map(|i| &map.blocks[i]);
        let trace = c.block.and_then(|i| traces.get(&i));
        let target = match c.target {
            // Without an alignment the edit itself is the reason to report.
            Err(_) if trace.is_none() && block.is_some_and(reopenable) => Err(EDITED),
            other => other,
        };
        let (b, target) = match (block, target) {
            (Some(b), Ok(target)) => (b, target),
            (_, target) => {
                let reason = target.err().unwrap_or(UNALIGNED);
                let counted = !c.located || reason == UNALIGNED;
                if counted {
                    result.unaligned += 1;
                }
                let row = || Unresolved {
                    page: c.page,
                    block: block.map(|b| b.element.id.clone()),
                    words: c.slots,
                    other_words: c.other_words,
                    current: c.current,
                    alternative: c.alternative,
                    reason,
                };
                let report = diagnostics.as_deref_mut().filter(|_| counted);
                if c.source == SourceKind::AlternativeOcr {
                    if let Some(report) = report {
                        report.unresolved_indices.push(result.unresolved.len());
                    }
                    result.unresolved.push(row());
                } else if let Some(report) = report {
                    report.non_ocr.push(AlignmentFailure {
                        source: c.source,
                        row: row(),
                    });
                }
                continue;
            }
        };
        let offset = match target {
            Target::Open(offset) => offset,
            Target::Settled(offset) => {
                result.settled.push(Settled {
                    page: c.page,
                    block: b.element.id.clone(),
                    words: c.slots,
                    other_words: c.other_words,
                    offset,
                    current: c.current,
                    alternative: c.alternative,
                    source: c.source,
                });
                continue;
            }
        };
        let (left, right) = context(&b.element.text, offset, offset + c.current.len());
        // If both engines saw a printed spelling the editor can
        // still flag it, but human review owns the correction.
        let supported = c
            .slots
            .iter()
            .any(|&id| map.input.pages[c.page as usize - 1].words[id as usize].corroborated);
        let review = c.check != Check::Standard
            || c.source == SourceKind::Recovery
            || supported
            || sensitive(&c.current, &c.alternative)
            || !c.current.contains(char::is_alphabetic)
            || !c.alternative.contains(char::is_alphabetic);
        let mut question = Question {
            page: c.page,
            block: b.element.id.clone(),
            words: c.slots,
            other_words: c.other_words,
            offset,
            current: c.current,
            alternative: c.alternative,
            left,
            right,
            source: c.source,
            reason: if supported
                && c.source != SourceKind::Recovery
                && !matches!(
                    c.check,
                    Check::PageNumber | Check::Detached | Check::Centered
                ) {
                "local OCR confirms current text"
            } else {
                c.reason
            },
            support: c.support,
            review,
            base: None,
        };
        if let Some(trace) = trace {
            let offset = trace.original_offset(offset);
            let end = offset + question.current.len();
            let (left, right) = context(&trace.original, offset, end);
            question.base = Some(Box::new(Question {
                offset,
                left,
                right,
                ..question.clone()
            }));
            // A model never gets to revise a block that a person has edited.
            question.review = true;
        }
        // A second reader may substantiate exactly the manual choice a
        // reviewer already marked. Keep the original question identity,
        // including its source context, while publishing the new evidence.
        if c.check == Check::PageNumber
            && let [slot] = question.words.as_slice()
            && let Some((_, earlier)) = references.get(&(question.page, *slot))
            && question.current == earlier.current
            && question.alternative == earlier.rival
        {
            let mut original = question
                .base
                .take()
                .unwrap_or_else(|| Box::new(question.clone()));
            original.other_words.clear();
            original.source = SourceKind::Recovery;
            original.reason = earlier.reason;
            original.support = earlier.support;
            original.review = true;
            question.base = Some(original);
        }
        if question.source == SourceKind::AlternativeOcr
            && question
                .words
                .first()
                .is_some_and(|&slot| obscured.contains(&(question.page, slot)))
        {
            // Keep older bookmarks for this reading. The current plan still
            // reflects the stricter policy and invalidates stale approvals.
            if question.base.is_none() {
                question.base = Some(Box::new(question.clone()));
            }
            question.review = true;
            question.reason = "Several lines disagree at this margin. Check the first letters.";
        }
        if question
            .words
            .iter()
            .chain(&question.other_words)
            .any(|&id| {
                map.input.pages[question.page as usize - 1]
                    .words
                    .get(id as usize)
                    .is_some_and(|w| w.contrasting_ink == Some(true))
            })
        {
            // The ink is a reason to stop, never a vote for either reading.
            if question.base.is_none() {
                question.base = Some(Box::new(question.clone()));
            }
            question.review = true;
            question.reason = "Contrasting ink in this area. Inspect the original.";
        }
        result.questions.push(question);
    }
    result.questions.sort_by_key(|q| (q.page, q.words[0]));
    result.settled.sort_by_key(|s| (s.page, s.words[0]));
    (result, index)
}

/// An offer belongs to one immutable source map. Only this module can
/// construct it or change its scope. Drop it at the end of the request.
pub struct Prepared<'a> {
    map: &'a SourceMap,
    plan: Plan,
    index: Index,
}

pub fn prepare(map: &SourceMap) -> Prepared<'_> {
    let (plan, mut all) = build(map);
    // A model can stay resident for minutes. Keep just the addressed slots
    // and their original alignments, including those of edited blocks.
    let mut index = Index::default();
    for q in &plan.questions {
        for &word in &q.words {
            let key = (q.page, word);
            if let Some(&owner) = all.owners.get(&key) {
                index.owners.insert(key, owner);
                if let Some((block, _)) = owner.position
                    && let Some(spans) = all.spans.remove(&block)
                {
                    index.spans.insert(block, spans);
                }
            }
        }
    }
    Prepared { map, plan, index }
}

impl Prepared<'_> {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Apply a page selection after computing full-document usage evidence.
    pub fn restrict_to_page(&mut self, page: u32) {
        self.plan.questions.retain(|q| q.page == page);
        self.plan.settled.retain(|q| q.page == page);
        self.plan.unresolved.retain(|q| q.page == page);
    }

    pub fn changes<'a>(
        &self,
        selected: impl IntoIterator<Item = &'a Question>,
    ) -> Result<Vec<Change>, EditError> {
        materialize(self.map, &self.plan, &self.index, selected)
    }
}

// Slots are disjoint across a plan, so the sort key finds the only match.
fn offered(questions: &[Question], q: &Question) -> bool {
    let key = |q: &Question| (q.page, q.words.first().copied());
    questions
        .binary_search_by_key(&key(q), key)
        .is_ok_and(|i| questions[i] == *q)
}

/// Materialize selected options against exact source slices. Group changes by
/// block so adjacent corrections remain one undoable edit with one preimage.
/// Every selection must match a question in a fresh plan, including its
/// alternative and review status. Callers can change a cloned question.
pub fn changes<'a>(
    map: &SourceMap,
    selected: impl IntoIterator<Item = &'a Question>,
) -> Result<Vec<Change>, EditError> {
    let mut choices = selected.into_iter().peekable();
    if choices.peek().is_none() {
        return Ok(Vec::new());
    }
    let (current, index) = build(map);
    materialize(map, &current, &index, choices)
}

fn materialize<'a>(
    map: &SourceMap,
    current: &Plan,
    index: &Index,
    selected: impl IntoIterator<Item = &'a Question>,
) -> Result<Vec<Change>, EditError> {
    let mut groups: BTreeMap<&str, Vec<&Question>> = BTreeMap::new();
    for choice in selected {
        groups.entry(&choice.block).or_default().push(choice);
    }
    let fail = || EditError("The correction targets changed. Refresh the review.".into());
    let mut changes = Vec::new();
    if groups.is_empty() {
        return Ok(changes);
    }
    for (block, b) in map.blocks.iter().enumerate() {
        let e = &b.element;
        let Some(mut edits) = groups.remove(e.id.as_str()) else {
            continue;
        };
        if !b.visible() || (exclusion(b).is_some() && !reopenable(b)) {
            return Err(fail());
        }
        // Correct source coordinates alone cannot authenticate the alternative.
        if !edits.iter().all(|q| offered(&current.questions, q)) {
            return Err(fail());
        }
        edits.sort_by_key(|q| q.offset);
        let mut after = String::new();
        let mut at = 0;
        // The review knows each selected occurrence. Keep that evidence
        // across saves, including after the last printed mark is gone.
        let mut ranges = Vec::with_capacity(edits.len());
        for q in edits {
            let end = q.offset.checked_add(q.current.len()).ok_or_else(fail)?;
            let position = index.owner(q.page, &q.words).ok_or_else(fail)?;
            if position.0 != block
                || e.page != q.page
                || unsupported_reading(map, q.page, &q.words, &q.other_words)
                || index.known_offset(map, position, q.words.len(), &q.current) != Some(q.offset)
            {
                return Err(fail());
            }
            after.push_str(e.text.get(at..q.offset).ok_or_else(fail)?);
            after.push_str(&q.alternative);
            ranges.push(super::TextEdit {
                start: q.offset,
                end,
                new_end: after.len(),
            });
            at = end;
        }
        after.push_str(&e.text[at..]);
        changes.push(Change::Text {
            id: e.id.clone(),
            before: e.text.clone(),
            after,
            edits: Some(ranges),
        });
    }
    if !groups.is_empty() {
        return Err(fail());
    }
    Ok(changes)
}
