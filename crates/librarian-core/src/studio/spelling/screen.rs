//! Locate suspect lines for a second look, and propose the few damaged words
//! that the document's own usage settles.
use super::{COMMON, GLYPHS, WIDE, common_form, core, glue_word, listed, recognized, scan};
use crate::layout::{DocumentInput, Rect, Role, Word};
use crate::studio::{Layer, SourceMap};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

// Where to look again. `doubts` questions a source slot without choosing a
// replacement, so it can use weaker evidence than `suggest`. Its scores order
// a reading budget. They never reach the cleaning plan or an edit. `recovery`
// does name a replacement and shares only the survey of the document.

/// One block of prose: a zero-based page index and word slots in reading order.
pub(in crate::studio) struct Run {
    pub page: usize,
    pub words: Vec<u32>,
}

/// Scores up to this value rest on an unfamiliar spelling alone.
pub(in crate::studio) const PLAIN: u8 = 16;
/// Scores from this value rest on another reading the document itself uses.
const ATTESTED: u8 = 34;
const MAX_TOKENS: usize = 1_500_000;
const MAX_TYPES: usize = 200_000;
const MAX_PAIRS: usize = 400_000;
const MAX_ASSESSED: usize = 20_000;

// One printed shape against two, tried in both directions.
const JOINED: &[(&str, &str)] = &[
    ("m", "in"),
    ("m", "ni"),
    ("m", "iu"),
    ("m", "ui"),
    ("n", "ii"),
    ("u", "ii"),
    ("u", "li"),
    ("u", "il"),
    ("u", "ti"),
    ("h", "il"),
    ("h", "ii"),
    ("k", "lc"),
    ("k", "ic"),
    ("d", "el"),
    ("d", "ol"),
    ("d", "tl"),
    ("d", "th"),
    ("w", "iv"),
    ("w", "vi"),
    ("w", "tv"),
    ("b", "lo"),
    ("b", "li"),
    ("a", "ci"),
    ("g", "cj"),
    ("nn", "mi"),
];

// Letter triples, with word edges, that occur in either word list.
static TRIPLES: LazyLock<Vec<bool>> = LazyLock::new(|| {
    let mut found = vec![false; 27 * 27 * 27];
    for word in COMMON.iter().chain(WIDE.iter()) {
        for i in 0..word.len() {
            found[triple(word.as_bytes(), i)] = true;
        }
    }
    found
});

fn triple(s: &[u8], i: usize) -> usize {
    let code = |j: Option<usize>| {
        j.and_then(|j| s.get(j))
            .filter(|c| c.is_ascii_lowercase())
            .map_or(0, |c| usize::from(c - b'a') + 1)
    };
    (code(i.checked_sub(1)) * 27 + code(Some(i))) * 27 + code(i.checked_add(1))
}

fn strange(s: &str) -> bool {
    (0..s.len()).any(|i| !TRIPLES[triple(s.as_bytes(), i)])
}

fn roman(s: &str) -> bool {
    s.bytes().all(|b| b"ivxlcdm".contains(&b))
}

// The lists are American and omit many regular derivatives. Without these
// rules, ordinary British and older prose would consume the reading budget.
// Callers pass lowercase ASCII.
pub(in crate::studio) fn familiar(s: &str) -> bool {
    if s.len() < 2 {
        return matches!(s, "a" | "i" | "o");
    }
    if listed(s)
        || glue_word(s)
        || matches!(
            s,
            "etc"
                | "viz"
                | "ibid"
                | "cf"
                | "eg"
                | "ie"
                | "pp"
                | "vol"
                | "vols"
                | "esq"
                | "op"
                | "cit"
        )
    {
        return true;
    }
    // Function words do not inflect. A stemmer would accept "thes".
    if ["s", "es", "ed", "er", "est", "ing", "ly"]
        .iter()
        .any(|suffix| {
            s.strip_suffix(suffix).is_some_and(|b| {
                matches!(
                    b,
                    "the"
                        | "and"
                        | "that"
                        | "with"
                        | "for"
                        | "this"
                        | "from"
                        | "not"
                        | "which"
                        | "they"
                        | "but"
                        | "was"
                        | "are"
                )
            })
        })
    {
        return false;
    }
    if ["here", "there", "where"].iter().any(|head| {
        s.strip_prefix(head).is_some_and(|t| {
            matches!(
                t,
                "of" | "at"
                    | "to"
                    | "in"
                    | "by"
                    | "on"
                    | "with"
                    | "from"
                    | "upon"
                    | "after"
                    | "unto"
                    | "for"
                    | "as"
                    | "under"
                    | "through"
                    | "into"
                    | "withal"
                    | "abouts"
            )
        })
    }) || s.strip_suffix("soever").is_some_and(|h| {
        matches!(
            h,
            "how"
                | "who"
                | "whom"
                | "what"
                | "which"
                | "where"
                | "when"
                | "whence"
                | "whither"
                | "whose"
        )
    }) {
        return true;
    }
    recognized(s) || derived(s, 2)
}

fn derived(s: &str, depth: u8) -> bool {
    if depth == 0 || s.len() < 5 {
        return false;
    }
    let known = |b: &str| b.len() >= 3 && !glue_word(b) && (recognized(b) || derived(b, depth - 1));
    for (suffix, shortest) in [
        ("less", 3),
        ("ful", 3),
        ("like", 3),
        ("able", 4),
        ("ible", 4),
        ("ably", 4),
        ("ment", 4),
        ("ments", 4),
        ("ship", 4),
        ("hood", 4),
        ("ward", 4),
        ("wards", 4),
        ("wise", 4),
        ("dom", 4),
        ("fold", 3),
        ("man", 4),
        ("men", 4),
        ("ish", 4),
        ("ism", 4),
        ("ist", 4),
        ("ists", 4),
        ("ity", 4),
        ("ities", 4),
        ("al", 4),
        ("ally", 4),
        ("ous", 4),
        ("ously", 4),
        ("ize", 4),
        ("ized", 4),
        ("izing", 4),
        ("ation", 4),
        ("ations", 4),
        ("or", 4),
        ("ors", 4),
        ("ers", 3),
        ("ings", 3),
        ("en", 4),
        ("y", 4),
        ("ness", 4),
        ("ly", 4),
        ("s", 4),
        ("ed", 4),
        ("ing", 4),
        ("eth", 3),
        ("st", 3),
    ] {
        let Some(base) = s.strip_suffix(suffix).filter(|b| b.len() >= shortest) else {
            continue;
        };
        if known(base) {
            return true;
        }
        if suffix.starts_with(['a', 'e', 'i', 'o', 'y']) {
            let short = &base[..base.len() - 1];
            if known(&format!("{base}e"))
                || (short.ends_with(&base[base.len() - 1..]) && known(short))
            {
                return true;
            }
        }
        if let Some(stem) = base.strip_suffix('i')
            && known(&format!("{stem}y"))
        {
            return true;
        }
    }
    // A prefix that is also a word could hide a missing space: ask for more.
    for (prefix, shortest) in [
        ("un", 4),
        ("non", 4),
        ("dis", 4),
        ("mis", 4),
        ("re", 5),
        ("pre", 5),
        ("sub", 5),
        ("fore", 4),
        ("super", 4),
        ("inter", 5),
        ("anti", 5),
        ("semi", 4),
        ("counter", 4),
        ("trans", 5),
        ("im", 5),
        ("ir", 5),
        ("be", 5),
        ("en", 5),
        ("co", 6),
        ("in", 7),
        ("over", 6),
        ("under", 6),
        ("out", 6),
        ("up", 7),
    ] {
        if s.strip_prefix(prefix)
            .is_some_and(|b| b.len() >= shortest && known(b))
        {
            return true;
        }
    }
    [
        ("our", "or"),
        ("ise", "ize"),
        ("ising", "izing"),
        ("isation", "ization"),
        ("yse", "yze"),
        ("ysing", "yzing"),
        ("tre", "ter"),
        ("bre", "ber"),
        ("ence", "ense"),
        ("xion", "ction"),
        ("ogue", "og"),
        ("oe", "e"),
        ("ae", "e"),
        ("oul", "ol"),
        ("lful", "llful"),
        ("lment", "llment"),
        ("gement", "gment"),
        ("amme", "am"),
        ("ick", "ic"),
    ]
    .iter()
    .any(|&(from, to)| {
        s.match_indices(from)
            .any(|(at, _)| known(&format!("{}{to}{}", &s[..at], &s[at + from.len()..])))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Lower,
    Capital,
    Mixed,
    /// Numbers, symbols, other scripts' punctuation and oversized strings.
    Opaque,
}

struct Token<'a> {
    text: &'a str,
    slot: u32,
    shape: Shape,
    known: bool,
    /// No mark separates this token from its left or right neighbor.
    fresh: bool,
    open: bool,
    /// First word of a sentence, where a capital is not evidence of a name.
    start: bool,
    stop: bool,
    elided: bool,
    /// Either half of a word divided at a line end.
    wrap: bool,
}

pub(in crate::studio) fn bare(text: &str) -> &str {
    let s = text.trim_matches(|c: char| "\"'“”‘’«»()[]*,.:;!?…—–".contains(c));
    s.strip_suffix("'s")
        .or_else(|| s.strip_suffix("’s"))
        .unwrap_or(s)
}

fn shape(s: &str) -> Shape {
    let lower = |s: &str| s.bytes().all(|b| b.is_ascii_lowercase());
    if s.is_empty() || s.len() > 32 {
        Shape::Opaque
    } else if lower(s) {
        Shape::Lower
    } else if s.as_bytes()[0].is_ascii_uppercase() && lower(&s[1..]) {
        Shape::Capital
    } else if s.contains(char::is_alphabetic) {
        Shape::Mixed
    } else {
        Shape::Opaque
    }
}

fn divided(w: &Word) -> bool {
    w.hyphen
        || w.text
            .strip_suffix(['-', '\u{ad}', '‐', '‑', '¬'])
            .is_some_and(|s| s.ends_with(char::is_alphabetic))
}

#[derive(Default)]
struct Corpus<'a> {
    counts: HashMap<&'a str, u32>,
    pairs: HashMap<(&'a str, &'a str), u32>,
}

impl Corpus<'_> {
    fn count(&self, s: &str) -> u32 {
        self.counts.get(s).copied().unwrap_or(0)
    }

    fn pair(&self, a: &str, b: &str) -> u32 {
        self.pairs.get(&(a, b)).copied().unwrap_or(0)
    }

    // Occurrences of an unfamiliar word with its capitalized and inflected
    // forms. A term the author keeps using is vocabulary, not damage.
    fn family(&self, s: &str) -> u32 {
        let mut total = self.count(s);
        let mut title = s.to_owned();
        title[..1].make_ascii_uppercase();
        total = total.saturating_add(self.count(&title));
        let mut add = |form: &str| {
            let n = self.count(form);
            if n > 0 && !familiar(form) {
                total = total.saturating_add(n);
            }
        };
        for suffix in ["s", "es", "ed", "ing", "ly", "al", "ic"] {
            add(&format!("{s}{suffix}"));
            if let Some(base) = s.strip_suffix(suffix).filter(|b| b.len() >= 4) {
                add(base);
            }
        }
        total
    }
}

fn merged(s: &str, family: u32, corpus: &Corpus<'_>) -> bool {
    s.len() >= 4
        && (1..s.len()).any(|at| {
            let (a, b) = s.split_at(at);
            let used = |w: &str| w.len() >= 4 && COMMON.contains(w) && corpus.count(w) > 0;
            match (glue_word(a), glue_word(b)) {
                (true, true) => corpus.count(a) > 0 && corpus.count(b) > 0,
                _ if family > 2 => false,
                (true, false) => a != "be" && used(b),
                (false, true) => b.len() > 1 && used(a),
                (false, false) => used(a) && used(b) && corpus.pair(a, b) > 0,
            }
        })
}

/// Score one unfamiliar lowercase ASCII spelling. Zero means leave it alone.
fn explain(s: &str, corpus: &Corpus<'_>) -> u8 {
    let len = s.len();
    if len < 2 {
        // A lone stem in a sentence is usually the pronoun.
        return if s == "l" { 36 } else { 0 };
    }
    if roman(s) {
        return 0;
    }
    let family = corpus.family(s);
    let mut best: u8 = if merged(s, family, corpus) { 40 } else { 0 };
    let mut buffer = String::with_capacity(len + 2);
    let mut offer = |at: usize, width: usize, with: &str, glyph: bool| {
        buffer.clear();
        buffer.push_str(&s[..at]);
        buffer.push_str(with);
        buffer.push_str(&s[at + width..]);
        let rival = buffer.as_str();
        let common = COMMON.contains(rival) || glue_word(rival);
        if !(common || WIDE.contains(rival) || glyph && common_form(rival)) {
            return best;
        }
        let support = corpus.count(rival);
        // Terminology guard: a repeated form needs a far more frequent rival.
        if family > 1 && support < family.saturating_mul(3) {
            return best;
        }
        let score = match (glyph, support) {
            // Nearly every short string is one letter from some word.
            (true, 10..) if len < 4 && common => 36,
            _ if len < 4 => 0,
            (true, 3..) => 40,
            (true, 1..) => 34,
            (true, 0) if common && len >= 5 => 28,
            (true, 0) if len >= 6 => 22,
            (false, 5..) => 30,
            (false, 1..) if len >= 6 => 24,
            (false, 0) if common && len >= 7 => 18,
            _ => 0,
        };
        best = best.max(score);
        best
    };
    let mut top = 0;
    for &(from, to) in GLYPHS {
        for (at, _) in s.match_indices(from) {
            top = offer(at, from.len(), to, true);
        }
    }
    for &(one, two) in JOINED {
        for (from, to) in [(one, two), (two, one)] {
            for (at, _) in s.match_indices(from) {
                top = offer(at, from.len(), to, true);
            }
        }
    }
    // Any other single slip: a changed, lost, extra or transposed letter.
    if top < 30 && len >= 4 {
        const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";
        for at in 0..=len {
            for k in 0..LETTERS.len() {
                offer(at, 0, &LETTERS[k..k + 1], false);
                if at < len {
                    offer(at, 1, &LETTERS[k..k + 1], false);
                }
            }
            if at < len {
                offer(at, 1, "", false);
            }
            if at + 1 < len {
                let swapped: String = s[at..at + 2].chars().rev().collect();
                offer(at, 2, &swapped, false);
            }
        }
    }
    let odd = len >= 4 && strange(s);
    match best {
        0 if family > 1 => 0,
        0 if odd => PLAIN,
        0 if len >= 5 => 10,
        0 => 0,
        _ => best + if odd { 4 } else { 0 },
    }
}

// Tokens that mix cases, digits, marks or accents. Report only when undoing
// the mixture leaves English; codes, names and references then stay silent.
fn jumbled(s: &str, corpus: &Corpus<'_>) -> u8 {
    if s.contains([
        '/', '\\', '@', '_', '#', '=', '+', '&', '%', '$', '<', '>', '{', '}', '�',
    ]) {
        return 0;
    }
    let letters = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphabetic());
    let word = |s: &str| letters(s) && familiar(&s.to_ascii_lowercase());
    if letters(s) {
        if !s.bytes().any(|b| b.is_ascii_lowercase()) {
            return 0;
        }
        let plain = s.to_ascii_lowercase();
        if s.len() < 3 {
            return if glue_word(&plain) { 38 } else { 0 };
        }
        if familiar(&plain) {
            return 38;
        }
        let stems = s.replace('I', "l");
        if stems != s && stems.bytes().skip(1).all(|b| b.is_ascii_lowercase()) && word(&stems) {
            return 40;
        }
        let seam = s
            .as_bytes()
            .windows(2)
            .position(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase());
        if let Some(at) = seam {
            let (a, b) = plain.split_at(at + 1);
            if a.len() > 1
                && b.len() > 1
                && (glue_word(a) || glue_word(b))
                && familiar(a)
                && familiar(b)
            {
                return 36;
            }
        }
        return 0;
    }
    if s.bytes().all(|b| b.is_ascii_alphanumeric()) {
        let digits = s.bytes().filter(u8::is_ascii_digit).count();
        if digits > 2 || digits == s.len() || s.bytes().skip(1).any(|b| b.is_ascii_uppercase()) {
            return 0;
        }
        // A note reference or verse number set against a sound word.
        let head = s.trim_end_matches(|c: char| c.is_ascii_digit());
        let tail = s.trim_start_matches(|c: char| c.is_ascii_digit());
        if (head != s && word(head)) || (tail != s && word(tail)) {
            return 0;
        }
        let hit = ['l', 'i', 't'].into_iter().any(|stem| {
            let text: Option<String> = s
                .chars()
                .map(|c| match c {
                    '0' => Some('o'),
                    '1' => Some(stem),
                    '5' => Some('s'),
                    '6' => Some('b'),
                    '9' => Some('g'),
                    c if c.is_ascii_digit() => None,
                    c => Some(c.to_ascii_lowercase()),
                })
                .collect();
            text.is_some_and(|t| glue_word(&t) || (t.len() > 2 && familiar(&t)))
        });
        return if hit { 40 } else { 0 };
    }
    let hyphen = |c: char| matches!(c, '-' | '\u{ad}' | '‐' | '‑' | '–' | '—');
    if s.contains(hyphen) {
        let parts: Vec<_> = s.split(hyphen).collect();
        if parts.len() > 4 || !parts.iter().all(|p| letters(p)) || word(&parts.concat()) {
            return 0;
        }
        return parts
            .iter()
            .filter(|p| p.len() >= 4 && shape(p) == Shape::Lower && !familiar(p))
            .map(|p| explain(p, corpus))
            .filter(|&n| n >= ATTESTED)
            .max()
            .map_or(0, |n| n - 6);
    }
    if s.chars().any(|c| !c.is_ascii() && c.is_alphabetic()) {
        // Specks over a plain letter. A diaeresis is ordinary older spelling.
        let plain: Option<String> = s
            .chars()
            .map(|c| match c {
                'à' | 'á' | 'â' | 'ã' | 'å' => Some('a'),
                'è' | 'é' | 'ê' => Some('e'),
                'ì' | 'í' | 'î' => Some('i'),
                'ò' | 'ó' | 'ô' | 'õ' => Some('o'),
                'ù' | 'ú' | 'û' => Some('u'),
                'ç' => Some('c'),
                c if c.is_ascii_lowercase() => Some(c),
                _ => None,
            })
            .collect();
        return if plain.is_some_and(|t| corpus.count(&t) >= 5 && familiar(&t)) {
            32
        } else {
            0
        };
    }
    let mut marks = s.char_indices().filter(|(_, c)| !c.is_alphanumeric());
    let (Some((at, c)), None) = (marks.next(), marks.next()) else {
        return 0;
    };
    let (a, b) = (&s[..at], &s[at + c.len_utf8()..]);
    if matches!(c, '\'' | '’' | '‘') || !letters(a) || !letters(b) || (c == '.' && a.len() == 1)
    {
        return 0;
    }
    if a.len() + b.len() >= 4 && word(&format!("{a}{b}")) {
        return 36;
    }
    let glued = glue_word(&a.to_ascii_lowercase()) || glue_word(&b.to_ascii_lowercase());
    if ",;:.!?".contains(c) && a.len() > 1 && b.len() > 1 && glued && word(a) && word(b) {
        30
    } else {
        0
    }
}

// Every spelling one glyph confusion away, repeats included.
fn reshaped(s: &str) -> impl Iterator<Item = String> {
    let both = JOINED
        .iter()
        .flat_map(|&(one, two)| [(one, two), (two, one)]);
    GLYPHS
        .iter()
        .copied()
        .chain(both)
        .flat_map(move |(from, to)| {
            s.match_indices(from)
                .map(move |(at, _)| format!("{}{to}{}", &s[..at], &s[at + from.len()..]))
        })
}

// Frequent words one glyph away from a rare but valid one.
fn lookalikes<'a>(s: &str, corpus: &Corpus<'a>) -> Vec<&'a str> {
    let seen = corpus.count(s);
    let mut out = Vec::new();
    if s.len() < 2 || seen == 0 || seen > 3 {
        return out;
    }
    for rival in reshaped(s) {
        if let Some((&key, &n)) = corpus.counts.get_key_value(rival.as_str())
            && n >= 5 * seen
            && !out.contains(&key)
            && familiar(key)
        {
            out.push(key);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Join {
    Apart,
    /// Halves of one word on the same printed row.
    Split(u8),
    /// The line-end hyphen is missing. Layout, not a misread glyph.
    Wrap,
}

fn join(a: &Token<'_>, b: &Token<'_>, same_row: bool, corpus: &Corpus<'_>) -> Join {
    if !a.open
        || !b.fresh
        || a.wrap
        || b.wrap
        || b.shape != Shape::Lower
        || !(a.shape == Shape::Lower || (a.shape == Shape::Capital && !a.known))
        || a.text.len() + b.text.len() > 32
    {
        return Join::Apart;
    }
    let sound = a.known && b.known;
    if sound
        && (!same_row || a.text.len() < 2 || b.text.len() < 2 || corpus.pair(a.text, b.text) != 1)
    {
        return Join::Apart;
    }
    let mut whole = format!("{}{}", a.text, b.text);
    whole.make_ascii_lowercase();
    if sound {
        // Older prose prints many open compounds. Require the closed form to
        // be this document's habit and the open form to be unique.
        return if whole.len() >= 5 && COMMON.contains(whole.as_str()) && corpus.count(&whole) >= 5 {
            Join::Split(26)
        } else {
            Join::Apart
        };
    }
    if !glue_word(&whole) && (whole.len() < 5 || !(listed(&whole) || common_form(&whole))) {
        return Join::Apart;
    }
    if same_row {
        Join::Split(38)
    } else {
        Join::Wrap
    }
}

fn level(a: Rect, b: Rect) -> bool {
    (a.cy() - b.cy()).abs() <= 0.5 * a.h.max(b.h)
}

struct Survey<'a> {
    corpus: Corpus<'a>,
    /// Tokens of each run, in the order of the runs.
    text: Vec<Vec<Token<'a>>>,
    /// Lowercase words, not counting those divided at a line end.
    lower: usize,
    /// Without a mostly familiar document, unfamiliarity alone means little.
    clean: bool,
}

// None unless the runs contain English prose within the size limits.
fn survey<'a>(input: &'a DocumentInput, runs: &[Run]) -> Option<Survey<'a>> {
    let mut corpus = Corpus::default();
    let mut known = HashMap::<&str, bool>::new();
    let mut glue = HashSet::new();
    let (mut total, mut lower, mut sound) = (0usize, 0usize, 0usize);
    let mut text = Vec::with_capacity(runs.len());
    let mut carry = false;
    for run in runs {
        let mut tokens: Vec<Token<'_>> = Vec::with_capacity(run.words.len());
        let mut start = true;
        let words = input
            .pages
            .get(run.page)
            .map(|p| p.words.as_slice())
            .unwrap_or_default();
        for &slot in &run.words {
            let Some(w) = words.get(slot as usize) else {
                continue;
            };
            total += 1;
            if total > MAX_TOKENS || known.len() > MAX_TYPES || corpus.counts.len() > MAX_TYPES {
                return None;
            }
            // Keep a boundary so words on opposite sides cannot form a phrase.
            // Neither punctuation nor a line-break mark is evidence here.
            if w.excluded == Some(crate::layout::Exclusion::Invisible) {
                tokens.push(Token {
                    text: "",
                    slot,
                    shape: Shape::Opaque,
                    known: false,
                    fresh: false,
                    open: false,
                    start: false,
                    stop: false,
                    elided: false,
                    wrap: false,
                });
                carry = false;
                start = false;
                continue;
            }
            let s = bare(&w.text);
            let shape = if w.excluded.is_some() || w.rotated {
                Shape::Opaque
            } else {
                shape(s)
            };
            let breaks = divided(w);
            let t = Token {
                text: s,
                slot,
                shape,
                known: matches!(shape, Shape::Lower | Shape::Capital)
                    && *known
                        .entry(s)
                        .or_insert_with(|| familiar(&s.to_ascii_lowercase())),
                fresh: w.text.starts_with(s),
                open: w.text.ends_with(s),
                start,
                stop: w.text.ends_with('.'),
                elided: w.text.starts_with(['\'', '’', '‘']),
                wrap: breaks || carry,
            };
            carry = breaks;
            start = w
                .text
                .trim_end_matches(['"', '\'', '”', '’', ')', ']', '»'])
                .ends_with(['.', '!', '?', ':']);
            if !t.wrap {
                match shape {
                    Shape::Lower | Shape::Capital => *corpus.counts.entry(s).or_default() += 1,
                    Shape::Mixed => {
                        for part in s
                            .split('-')
                            .filter(|p| p.len() < s.len() && self::shape(p) == Shape::Lower)
                        {
                            *corpus.counts.entry(part).or_default() += 1;
                        }
                    }
                    Shape::Opaque => (),
                }
            }
            if shape == Shape::Lower {
                if !t.wrap {
                    lower += 1;
                    sound += usize::from(t.known);
                }
                if glue_word(s) {
                    glue.insert(s);
                }
                if let Some(a) = tokens.last()
                    && a.shape == Shape::Lower
                    && a.open
                    && t.fresh
                    && !a.wrap
                    && !t.wrap
                {
                    // A full table only loses context evidence.
                    let key = (a.text, s);
                    if let Some(n) = corpus.pairs.get_mut(&key) {
                        *n += 1;
                    } else if corpus.pairs.len() < MAX_PAIRS {
                        corpus.pairs.insert(key, 1);
                    }
                }
            }
            tokens.push(t);
        }
        text.push(tokens);
    }
    (sound >= 40 && glue.len() >= 8).then(|| Survey {
        corpus,
        text,
        lower,
        clean: sound * 100 >= lower * 80,
    })
}

#[derive(Default)]
pub(in crate::studio) struct Doubts {
    pub ranks: HashMap<(u32, u32), u8>,
    pub phrases: HashSet<(u32, u32)>,
}

/// Source slots worth reading again, keyed by one-based page and word slot,
/// with a priority from 1 to 44. Empty unless the runs contain English prose.
pub(in crate::studio) fn doubts(input: &DocumentInput, runs: &[Run]) -> Doubts {
    let mut out = Doubts::default();
    let Some(Survey {
        corpus,
        text,
        clean,
        ..
    }) = survey(input, runs)
    else {
        return out;
    };
    let suspects = phrases::suspects(input, runs, &text, &corpus);
    let mut scores = HashMap::<&str, u8>::new();
    let mut rivals = HashMap::<&str, Vec<&str>>::new();
    let mut repeats = HashMap::<&str, u8>::new();
    for (run, tokens) in runs.iter().zip(&text) {
        let Some(page) = input.pages.get(run.page) else {
            continue;
        };
        // Prefix sums: words, familiar words, function words, unfamiliar words.
        // Unfamiliar capitals are probably names and count for neither side.
        let mut sums = Vec::with_capacity(tokens.len() + 1);
        let mut sum = [0u32; 4];
        sums.push(sum);
        for t in tokens {
            let small = t.shape == Shape::Lower;
            sum[0] += u32::from(small || t.known);
            sum[1] += u32::from(t.known);
            sum[2] += u32::from(small && glue_word(t.text));
            sum[3] += u32::from(small && !t.known);
            sums.push(sum);
        }
        let around = |i: usize, reach: usize, kind: usize| {
            let from = i.saturating_sub(reach);
            let to = (i + reach + 1).min(tokens.len());
            (sums[to][kind] - sums[from][kind]) - (sums[i + 1][kind] - sums[i][kind])
        };
        let joins: Vec<_> = tokens
            .windows(2)
            .map(|pair| {
                let (a, b) = (
                    page.words[pair[0].slot as usize].bbox,
                    page.words[pair[1].slot as usize].bbox,
                );
                join(&pair[0], &pair[1], level(a, b), &corpus)
            })
            .collect();
        for (i, t) in tokens.iter().enumerate() {
            let sides = [i.checked_sub(1).and_then(|j| joins.get(j)), joins.get(i)];
            if t.wrap || t.shape == Shape::Opaque || sides.contains(&Some(&Join::Wrap)) {
                continue;
            }
            let mut score = 0u8;
            for side in sides.into_iter().flatten() {
                if let Join::Split(n) = side {
                    score = score.max(*n);
                }
            }
            if t.known {
                if t.shape == Shape::Lower {
                    let prev = i
                        .checked_sub(1)
                        .map(|j| &tokens[j])
                        .filter(|p| p.shape == Shape::Lower && p.open && t.fresh && !p.wrap);
                    let next = tokens
                        .get(i + 1)
                        .filter(|n| n.shape == Shape::Lower && t.open && n.fresh && !n.wrap);
                    let context = |s: &str| {
                        (
                            prev.map_or(0, |p| corpus.pair(p.text, s)),
                            next.map_or(0, |n| corpus.pair(s, n.text)),
                        )
                    };
                    let (left, right) = context(t.text);
                    // A phrase used twice is the author's.
                    if left < 2 && right < 2 && (prev.is_some() || next.is_some()) {
                        for &rival in rivals
                            .entry(t.text)
                            .or_insert_with(|| lookalikes(t.text, &corpus))
                            .iter()
                        {
                            let (left, right) = context(rival);
                            if left > 0 && right > 0 && left.saturating_add(right) >= 4 {
                                score = score.max(32);
                            } else if glue_word(rival) && !glue_word(t.text) && left.max(right) >= 2
                            {
                                score = score.max(30);
                            }
                        }
                    }
                }
            } else {
                let full = scores.len() >= MAX_ASSESSED && !scores.contains_key(t.text);
                let mut own = if full {
                    0
                } else {
                    *scores.entry(t.text).or_insert_with(|| match t.shape {
                        Shape::Lower => explain(t.text, &corpus),
                        Shape::Capital => {
                            let small = t.text.to_ascii_lowercase();
                            if small.starts_with('i') && familiar(&format!("l{}", &small[1..])) {
                                36
                            } else {
                                // One letter from English is no evidence
                                // against a name, unless the document agrees.
                                Some(explain(&small, &corpus))
                                    .filter(|&n| n >= ATTESTED)
                                    .unwrap_or(0)
                            }
                        }
                        _ => jumbled(t.text, &corpus),
                    })
                };
                let silent = match t.shape {
                    Shape::Capital => t.text.len() < 2 || !(t.start || t.text.starts_with('I')),
                    Shape::Lower => {
                        t.elided || (t.text.len() == 1 && !(t.open && t.fresh))
                        // Abbreviations, and phrases in another language.
                        || (own < ATTESTED && ((t.stop && t.text.len() <= 4) || around(i, 2, 3) >= 2))
                        || (own <= PLAIN && !clean)
                    }
                    _ => false,
                };
                if silent {
                    own = 0;
                }
                score = score.max(own);
            }
            // Confirmed by the document's own usage: tolerate a damaged line.
            // Otherwise the sentence around the slot must read as English.
            let (share, function) = if score >= ATTESTED { (40, 1) } else { (65, 2) };
            let nearby = around(i, 10, 0);
            // Keep the original spelling ranks intact. A repeated phrase
            // can request a separate crop only in recognizable English.
            if nearby >= 5
                && suspects.contains(&(page.number, t.slot))
                && around(i, 10, 1) * 100 >= nearby * 40
                && around(i, 10, 2) >= 1
            {
                out.phrases.insert((page.number, t.slot));
            }
            if score == 0
                || nearby < 5
                || around(i, 10, 1) * 100 < nearby * share
                || around(i, 10, 2) < function
            {
                continue;
            }
            // Spread the budget over different forms before their repeats.
            let nth = repeats.entry(t.text).or_default();
            out.ranks
                .insert((page.number, t.slot), score.saturating_sub(2 * *nth).max(1));
            *nth = (*nth + 1).min(6);
        }
    }
    out
}

/// A replacement for a person to judge. `words` holds consecutive source
/// slots for a word, split word or ISBN field. `current` is their literal text.
pub(in crate::studio) struct Recovery {
    pub page: u32,
    pub words: Vec<u32>,
    pub current: String,
    pub rival: String,
    /// Body occurrences, clean index citations or matching labeled ISBN fields.
    pub support: u32,
    pub reason: &'static str,
}

const MAX_RECOVERIES: usize = 400;
/// Lowercase words needed before a document can vouch for its own spelling.
const MIN_PROSE: usize = 1_000;
/// Occurrences that make a word this document's ordinary usage.
const MIN_USE: u32 = 10;

fn function_word(s: &str) -> bool {
    glue_word(s) || matches!(s, "his" | "her" | "him" | "who")
}

// Labels and quantities. Never restore one, and never work beside one.
fn guarded(s: &str) -> bool {
    let base = s
        .strip_suffix("th")
        .or_else(|| s.strip_suffix('s'))
        .unwrap_or(s);
    base.ends_with("teen")
        || s.ends_with("tieth")
        || matches!(
            base,
            "section"
                | "subsection"
                | "article"
                | "clause"
                | "paragraph"
                | "subparagraph"
                | "schedule"
                | "exhibit"
                | "annex"
                | "appendix"
                | "chapter"
                | "statute"
                | "regulation"
                | "percent"
                | "dollar"
                | "cent"
                | "pound"
                | "two"
                | "three"
                | "third"
                | "four"
                | "five"
                | "fif"
                | "six"
                | "seven"
                | "eight"
                | "eigh"
                | "nine"
                | "nin"
                | "ten"
                | "eleven"
                | "twelve"
                | "twelf"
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
        )
}

// Real words one glyph away that the document itself prints.
fn attested(s: &str, corpus: &Corpus<'_>) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for rival in reshaped(s) {
        let n = corpus.count(&rival);
        if n > 0 && familiar(&rival) && !out.iter().any(|(r, _)| *r == rival) {
            out.push((rival, n));
        }
    }
    out
}

// `suggest` starts at four letters. Below that nearly every string is close to
// some word, so accept only a frequent function word with no attested rival.
fn repair(s: &str, corpus: &Corpus<'_>) -> Option<(String, u32)> {
    // Latin and abbreviations that ordinary sentences do contain.
    if !(2..=3).contains(&s.len()) || roman(s) || matches!(s, "al" | "bis" | "ln" | "lt") {
        return None;
    }
    let mut found = attested(s, corpus);
    let (rival, support) = found.pop()?;
    (found.is_empty()
        && function_word(&rival)
        && support >= MIN_USE.max(corpus.family(s).saturating_mul(20)))
    .then_some((rival, support))
}

// Two fragments of a word the document also prints whole. At least one must be
// unfamiliar: two valid words may be exactly what the author wrote.
fn whole(a: &Token<'_>, b: &Token<'_>, corpus: &Corpus<'_>) -> Option<(String, u32)> {
    if (a.known && b.known) || !matches!(join(a, b, true, corpus), Join::Split(_)) {
        return None;
    }
    let text = format!("{}{}", a.text, b.text);
    let function = function_word(&text);
    // Open spellings such as "non resident" are a style, not damage.
    let prefix = b.known
        && matches!(
            a.text,
            "non" | "co" | "pre" | "multi" | "intra" | "micro" | "macro" | "pseudo" | "anti"
        );
    if text.len() < 3 || prefix || guarded(&text) || matches!(text.as_str(), "first" | "second") {
        return None;
    }
    let mut seen = 0;
    for (part, other) in [(a, b), (b, a)] {
        // A lone letter beside a valid word is probably a symbol: "the n".
        if part.text.len() == 1 && (other.known || !function) {
            return None;
        }
        if part.known {
            continue;
        }
        // The fragment could be a damaged word of its own: "ot her".
        if part.text.bytes().all(|c| b"ivx".contains(&c))
            || (other.known && attested(part.text, corpus).iter().any(|r| r.1 >= MIN_USE))
        {
            return None;
        }
        seen = seen.max(corpus.family(part.text));
    }
    let support = corpus.count(&text);
    let least = if function { MIN_USE } else { 3 };
    (support >= least.max(seen.saturating_mul(3))).then_some((text, support))
}

// Unpunctuated lowercase from a scan that no second reading has confirmed.
fn literal(input: &DocumentInput, w: &Word) -> bool {
    scan(w)
        && !w.corroborated
        && w.quarter_turns == 0
        && core(input, w).is_some_and(|s| s.len() == w.text.len())
}

// Points between neighbors on one printed row. None across a gutter.
fn gap(a: &Word, b: &Word) -> Option<f32> {
    let (a, b) = (a.bbox, b.bbox);
    let h = a.h.max(b.h);
    let space = b.x - a.right();
    (a.finite()
        && b.finite()
        && a.area() > 0.
        && b.area() > 0.
        && level(a, b)
        && (-0.25 * h..=2.5 * h).contains(&space))
    .then_some(space)
}

// Tokens first..=last sit in running English, away from names, numbers,
// symbols, codes and labels.
fn prose(tokens: &[Token<'_>], first: usize, last: usize) -> bool {
    let near = |reach: usize| {
        tokens[first.saturating_sub(reach)..first]
            .iter()
            .chain(tokens[last + 1..].iter().take(reach))
    };
    let ordinary = |t: &Token<'_>| match t.shape {
        Shape::Lower => (t.known || t.text.len() > 1) && !guarded(t.text),
        Shape::Capital => {
            t.text == "I" || (t.start && t.known && !guarded(&t.text.to_ascii_lowercase()))
        }
        _ => false,
    };
    if !near(3).all(ordinary) {
        return false;
    }
    let (mut words, mut odd, mut glue) = (0, 0, 0);
    for t in near(8).filter(|t| t.shape == Shape::Lower) {
        words += 1;
        odd += usize::from(!t.known);
        glue += usize::from(glue_word(t.text));
    }
    words >= 6 && odd <= 1 && glue >= 2
}

// Parse whole endpoints only. A single letter cannot stand for a page, even
// when the opposite endpoint of a range contains digits.
fn endpoint(s: &str) -> Option<(u32, Option<char>)> {
    if !(1..=4).contains(&s.len()) || !s.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut change = None;
    let mut n = 0;
    for c in s.chars() {
        let digit = match c {
            '0'..='9' => c.to_digit(10)?,
            'l' | 'I' if change.is_none() => {
                change = Some(c);
                1
            }
            'O' | 'o' if change.is_none() => {
                change = Some(c);
                0
            }
            _ => return None,
        };
        n = n * 10 + digit;
        if n == 0 {
            return None;
        }
    }
    Some((n, change))
}

struct IndexTail {
    endpoints: Vec<u32>,
    suspect: Option<(u32, Recovery)>,
}

fn index_tail(page: u32, words: &[Word], slots: &[u32]) -> Option<IndexTail> {
    let mut tail = IndexTail {
        endpoints: Vec::new(),
        suspect: None,
    };
    let mut previous = "";
    for (i, &slot) in slots.iter().enumerate() {
        let w = words.get(slot as usize)?;
        if !scan(w) || w.origin == crate::layout::Origin::Model || w.excluded.is_some() || w.rotated
        {
            return None;
        }
        let raw = w.text.as_str();
        if tail.endpoints.is_empty() && !raw.bytes().any(|c| c.is_ascii_digit()) {
            if raw.contains(['§', '#', ':', '=', '/']) {
                return None;
            }
            previous = raw;
            continue;
        }
        // Require an alphabetic word before the entire ascending list. Never
        // restart after an identifier, section number or damaged locator.
        if tail.endpoints.is_empty() {
            let head = previous.strip_suffix(',').unwrap_or(previous);
            if head.chars().count() < 2
                || !head.chars().all(char::is_alphabetic)
                || matches!(
                    head.to_ascii_lowercase().trim_end_matches('s'),
                    "section" | "chapter" | "part" | "volume" | "figure" | "table" | "code"
                )
            {
                return None;
            }
        }
        let body = if i + 1 == slots.len() {
            raw.strip_suffix('.').unwrap_or(raw)
        } else {
            raw.strip_suffix(',')?
        };
        for (j, part) in body.split(['-', '–']).enumerate() {
            let (n, change) = endpoint(part)?;
            if j > 1 || n >= page || tail.endpoints.last().is_some_and(|&last| n <= last) {
                return None;
            }
            tail.endpoints.push(n);
            if let Some(c) = change {
                // A letter prefix on a freestanding number may be an identifier.
                if tail.suspect.is_some() || (j == 0 && part.starts_with(c)) {
                    return None;
                }
                let digit = if matches!(c, 'l' | 'I') { "1" } else { "0" };
                let question = Recovery {
                    page,
                    words: vec![slot],
                    current: raw.to_owned(),
                    rival: raw.replacen(c, digit, 1),
                    support: 0,
                    reason: "possible OCR digit in index page reference",
                };
                tail.suspect = Some((n, question));
            }
        }
    }
    Some(tail)
}

pub(in crate::studio) fn index_recovery(map: &SourceMap, out: &mut Vec<Recovery>) {
    let mut counts = HashMap::<u32, u32>::new();
    let mut pending = Vec::<(u32, Recovery, bool)>::new();
    let mut last = 0u32;
    // Source blocks are in page order. Do not borrow support across a gap
    // between index runs. Only entirely clean entries can vouch for a page.
    let mut flush = |counts: &mut HashMap<u32, u32>, pending: &mut Vec<(u32, Recovery, bool)>| {
        // A lone mixed token can also be a product code. Require two
        // clean entries citing the page and a second instance of the
        // same damaged form in this index run before asking a human.
        let mut repeats = HashMap::<String, usize>::new();
        for (_, r, _) in pending.iter() {
            *repeats
                .entry(r.current.trim_end_matches([',', '.']).to_owned())
                .or_default() += 1;
        }
        for (n, mut r, alone) in pending.drain(..) {
            if let Some(&support) = counts.get(&n) {
                if alone
                    && (support < 2
                        || repeats
                            .get(r.current.trim_end_matches([',', '.']))
                            .copied()
                            .unwrap_or(0)
                            < 2)
                {
                    continue;
                }
                r.support = support;
                out.push(r);
            }
        }
        counts.clear();
    };
    for b in &map.blocks {
        let e = &b.element;
        if b.layer != Layer::Index || e.role != Role::ListItem || e.page == 0 {
            continue;
        }
        let Some(page) = map
            .input
            .pages
            .get(e.page as usize - 1)
            .filter(|p| p.number == e.page)
        else {
            continue;
        };
        // A hidden cross-reference must not delimit an otherwise clean entry.
        if e.words.iter().any(|&id| {
            page.words
                .get(id as usize)
                .is_some_and(|w| w.excluded == Some(crate::layout::Exclusion::Invisible))
        }) {
            continue;
        }
        if e.page < last || e.page > last.saturating_add(1) {
            flush(&mut counts, &mut pending);
        }
        last = e.page;
        let mut slots = e.words.as_slice();
        if let Some(i) = slots.windows(2).position(|pair| {
            page.words
                .get(pair[0] as usize)
                .is_some_and(|w| w.text.ends_with('.'))
                && page
                    .words
                    .get(pair[1] as usize)
                    .is_some_and(|w| w.text.eq_ignore_ascii_case("see"))
        }) {
            slots = &slots[..=i];
        }
        let Some(tail) = index_tail(e.page, &page.words, slots) else {
            continue;
        };
        if let Some(candidate) = tail.suspect {
            pending.push((candidate.0, candidate.1, tail.endpoints.len() == 1));
        } else {
            for n in tail.endpoints {
                *counts.entry(n).or_default() += 1;
            }
        }
    }
    flush(&mut counts, &mut pending);
}

fn prose_recovery(map: &SourceMap) -> Vec<Recovery> {
    let input = &map.input;
    let mut runs = Vec::new();
    // Include edited and removed blocks. Their source slots do not change, so
    // accepting one choice cannot withdraw the evidence for its siblings.
    for b in &map.blocks {
        let e = &b.element;
        let Some(page) = e.page.checked_sub(1).map(|n| n as usize) else {
            continue;
        };
        if b.layer == Layer::Content
            && matches!(e.role, Role::Paragraph | Role::ListItem | Role::Footnote)
            && input.pages.get(page).is_some_and(|p| p.number == e.page)
        {
            let words = e.words.iter().copied();
            runs.push(Run {
                page,
                words: words.filter(|&id| Some(id) != b.marker).collect(),
            });
        }
    }
    let mut out = Vec::new();
    let Some(Survey { corpus, text, .. }) =
        survey(input, &runs).filter(|s| s.clean && s.lower >= MIN_PROSE)
    else {
        return out;
    };
    let mut repairs = HashMap::<&str, Option<(String, u32)>>::new();
    for (run, tokens) in runs.iter().zip(&text) {
        let page = &input.pages[run.page];
        let word = |i: usize| &page.words[tokens[i].slot as usize];
        let plain = |i: usize| !tokens[i].wrap && literal(input, word(i));
        // The space before token i + 1, if no mark separates it from token i
        // and the token at `context` is a sound lowercase word.
        let space = |i: usize, context: usize| {
            let (a, b, c) = (tokens.get(i)?, tokens.get(i + 1)?, tokens.get(context)?);
            (a.open && b.fresh && c.shape == Shape::Lower && c.known && !c.wrap)
                .then(|| gap(word(i), word(i + 1)))
                .flatten()
        };
        let left = |i: usize| i.checked_sub(1).and_then(|j| space(j, j));
        let right = |i: usize| space(i, i + 1);
        let split = |i: usize| {
            let (a, b) = (tokens.get(i)?, tokens.get(i + 1)?);
            if (a.known && b.known) || b.slot != a.slot + 1 || !plain(i) || !plain(i + 1) {
                return None;
            }
            let hit = whole(a, b, &corpus)?;
            // The break must be no wider than a word space beside it.
            let inner = gap(word(i), word(i + 1))?;
            let outer = [left(i), right(i + 1)]
                .into_iter()
                .flatten()
                .reduce(f32::max)?;
            let h = word(i).bbox.h.max(word(i + 1).bbox.h);
            (inner <= 0.6 * h && inner <= outer + 0.05 * h).then_some(hit)
        };
        let joins = |i: usize| join(&tokens[i], &tokens[i + 1], true, &corpus) != Join::Apart;
        for (i, t) in tokens.iter().enumerate() {
            let (last, hit, reason) = if let Some(hit) = split(i) {
                // Three fragments leave the boundary in doubt.
                if i.checked_sub(1).and_then(&split).is_some() || split(i + 1).is_some() {
                    continue;
                }
                (i + 1, Some(hit), "split word")
            } else if t.shape == Shape::Lower
                && !t.known
                && t.text.len() < 4
                && plain(i)
                && left(i).is_some()
                && right(i).is_some()
                && !joins(i - 1)
                && !joins(i)
            {
                let hit = repairs
                    .entry(t.text)
                    .or_insert_with(|| repair(t.text, &corpus));
                (i, hit.clone(), "damaged short word")
            } else {
                continue;
            };
            let Some((rival, support)) = hit.filter(|_| prose(tokens, i, last)) else {
                continue;
            };
            let parts = &tokens[i..=last];
            out.push(Recovery {
                page: page.number,
                words: parts.iter().map(|t| t.slot).collect(),
                current: parts.iter().map(|t| t.text).collect::<Vec<_>>().join(" "),
                rival,
                support,
                reason,
            });
        }
    }
    out
}

// Validate the entire reading, including its printed check character. Never
// derive a check character or use the residue to choose a substitution.
fn valid_isbn(s: &str) -> bool {
    let ten = s.len() == 10;
    if !ten
        && (s.len() != 13
            || !(s.starts_with("978") || s.starts_with("979"))
            || s.starts_with("9790"))
    {
        return false;
    }
    let mut sum = 0;
    for (i, c) in s.bytes().enumerate() {
        let digit = match c {
            b'0'..=b'9' => usize::from(c - b'0'),
            b'X' if ten && i == 9 => 10,
            _ => return false,
        };
        let weight = if ten {
            10 - i
        } else if i % 2 == 0 {
            1
        } else {
            3
        };
        sum += weight * digit;
    }
    sum != 0 && sum.is_multiple_of(if ten { 11 } else { 10 })
}

// Compare two observed fields in place. Permit a few letter confusions or
// one confused digit, not changes to both an edition number and its check.
fn isbn_match(read: &str, witness: &str) -> bool {
    if read.len() != witness.len() {
        return false;
    }
    // A damaged field can include up to three non-digit shapes.
    // Compare to a complete, labeled identifier already in this file.
    // In this case every legible numeric position must agree.
    if read.bytes().filter(u8::is_ascii_alphabetic).count() <= 3
        && read.bytes().filter(u8::is_ascii_digit).count() >= 7
        && read
            .bytes()
            .zip(witness.bytes())
            .all(|(a, b)| a == b || (a.is_ascii_alphabetic() && b.is_ascii_digit()))
    {
        return true;
    }
    let mut diff = read.bytes().zip(witness.bytes()).filter(|(a, b)| a != b);
    matches!(
        diff.next(),
        Some(
            (b'0' | b'3' | b'6' | b'9', b'8')
                | (b'8', b'0' | b'3' | b'6' | b'9')
                | (b'1', b'7')
                | (b'7', b'1')
        )
    ) && diff.next().is_none()
}

struct IsbnField {
    page: u32,
    slots: Vec<u32>,
    text: String,
    compact: String,
    suspect: bool,
}

fn isbn_field(page: u32, words: &[Word], slots: &[u32]) -> Option<IsbnField> {
    let word = |id: u32| {
        words
            .get(id as usize)
            .filter(|w| w.excluded != Some(crate::layout::Exclusion::Invisible))
    };
    let (&first, rest) = slots.split_first()?;
    let label = word(first)?;
    let name = label.text.strip_suffix(':').unwrap_or(&label.text);
    let length = if name.eq_ignore_ascii_case("ISBN") {
        None
    } else if name.eq_ignore_ascii_case("ISBN-10") {
        Some(10)
    } else if name.eq_ignore_ascii_case("ISBN-13") {
        Some(13)
    } else {
        return None;
    };
    let usable = |w: &Word| {
        w.excluded.is_none()
            && !w.rotated
            && w.quarter_turns == 0
            && w.origin != crate::layout::Origin::Model
    };
    if !usable(label) {
        return None;
    }
    let mut prev = label;
    let mut text = String::new();
    let mut compact = String::new();
    let mut suspect = true;
    let mut count = 0;
    for &id in rest {
        let w = word(id)?;
        if gap(prev, w).is_none() {
            break;
        }
        let part = w.text.as_str();
        if !part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '‐' | '‑' | '–'))
            || (part.len() > 1 && part.bytes().all(|c| c.is_ascii_alphabetic()))
        {
            if part.starts_with(|c: char| c.is_ascii_digit()) {
                return None;
            }
            break;
        }
        if !usable(w) || part.is_empty() || text.len() + part.len() + 1 > 128 {
            return None;
        }
        if count > 0 {
            text.push(' ');
        }
        text.push_str(part);
        compact.extend(part.chars().filter(char::is_ascii_alphanumeric));
        if compact.len() > 13 {
            return None;
        }
        suspect &= scan(w) && !w.corroborated;
        prev = w;
        count += 1;
    }
    if !matches!(compact.len(), 10 | 13)
        || length.is_some_and(|n| n != compact.len())
        || !text.ends_with(|c: char| c.is_ascii_alphanumeric())
    {
        return None;
    }
    compact.make_ascii_uppercase();
    Some(IsbnField {
        page,
        slots: rest[..count].to_vec(),
        text,
        compact,
        suspect,
    })
}

fn isbn_recovery(map: &SourceMap, out: &mut Vec<Recovery>) {
    let mut clean = Vec::<IsbnField>::new();
    let mut pending = Vec::new();
    for b in &map.blocks {
        let e = &b.element;
        if b.layer != Layer::Content || e.page == 0 {
            continue;
        }
        let Some(page) = map
            .input
            .pages
            .get(e.page as usize - 1)
            .filter(|p| p.number == e.page)
        else {
            continue;
        };
        for i in 0..e.words.len() {
            let Some(field) = isbn_field(e.page, &page.words, &e.words[i..]) else {
                continue;
            };
            // Bound comparisons even in catalogs. Never decide uniqueness
            // from a truncated set of witnesses.
            if clean.len() + pending.len() >= MAX_RECOVERIES {
                return;
            }
            if valid_isbn(&field.compact) {
                clean.push(field);
            } else if field.suspect {
                pending.push(field);
            }
        }
    }
    'target: for field in pending {
        let mut matches = clean.iter().filter(|other| {
            isbn_match(&field.compact, &other.compact)
                && (other.page != field.page
                    || !other.slots.iter().any(|s| field.slots.contains(s)))
        });
        let Some(first) = matches.next() else {
            continue;
        };
        let mut support = 1;
        for other in matches {
            if other.compact != first.compact {
                continue 'target;
            }
            support += 1;
        }
        out.push(Recovery {
            page: field.page,
            words: field.slots,
            current: field.text,
            rival: first.text.clone(),
            support,
            reason: "scanned ISBN disagrees with a labeled ISBN in this document",
        });
    }
}

// Hidden fonts say nothing about print style. Compare the speck with the
// confirmed row and the preceding line, even on the paragraph's last row.
fn speck_recovery(map: &SourceMap, out: &mut Vec<Recovery>) {
    let mut budget = MAX_TOKENS;
    let limit = out.len() + MAX_RECOVERIES;
    for block in &map.blocks {
        let e = &block.element;
        if block.layer != Layer::Content || e.role != Role::Paragraph || block.marker.is_some() {
            continue;
        }
        let Some(page) = map.input.pages.get(e.page.wrapping_sub(1) as usize) else {
            continue;
        };
        if page.number != e.page {
            continue;
        }
        let word = |id: u32| page.words.get(id as usize);
        for ids in e.words.windows(5) {
            if budget == 0 || out.len() >= limit {
                return;
            }
            budget -= 1;
            let Some(s) = word(ids[2]) else { continue };
            let r = s.bbox;
            if !(s.hidden
                && !s.corroborated
                && matches!(s.text.as_bytes(), [b'a'..=b'z'])
                && r.finite()
                && r.w > 0.
                && r.h > 0.
                && r.w.max(r.h) < 0.5
                && s.size > 0.
                && s.size < 1.)
            {
                continue;
            }
            let [Some(p), Some(q), Some(a), Some(b)] = [ids[0], ids[1], ids[3], ids[4]].map(word)
            else {
                continue;
            };
            let h = a.bbox.h;
            let ordinary = |w: &Word| {
                (2..=40).contains(&w.text.len())
                    && w.text.bytes().all(|c| c.is_ascii_lowercase())
                    && (0.42 * h..=1.6 * h).contains(&w.bbox.h)
            };
            if ![p, q, s, a, b].iter().all(|w| {
                w.excluded.is_none()
                    && !w.rotated
                    && w.quarter_turns == 0
                    && !w.hyphen
                    && w.baseline > 0.
                    && w.baseline.is_finite()
            }) || ![p, q, a, b].into_iter().all(ordinary)
                || !a.corroborated
                || !b.corroborated
                || gap(p, q).is_none()
                || gap(a, b).is_none()
                || !(r.w.max(r.h) < 0.07 * h
                    && (s.baseline - a.baseline).abs() <= 0.07 * h
                    && (b.baseline - a.baseline).abs() <= 0.25 * h
                    && (h..=3. * h).contains(&(a.baseline - q.baseline))
                    && q.bbox.x > a.bbox.x
                    && (r.x - e.bbox.x).abs() <= h
                    && (0.0..=h).contains(&(a.bbox.x - r.right())))
            {
                continue;
            }
            // Bound even repeated page-wide checks on malformed input.
            let cost = page.words.len().saturating_add(page.list_markers.len());
            if cost > budget {
                return;
            }
            budget -= cost;
            if page
                .list_markers
                .iter()
                .any(|m| ids[2..].contains(&m.first) || ids[2..].contains(&m.body))
                || page.words.iter().any(|w| {
                    matches!(w.excluded,
                    Some(crate::layout::Exclusion::OcrConflict(id)) if ids[2..].contains(&id))
                })
            {
                continue;
            }
            out.push(Recovery {
                page: e.page,
                words: ids[2..4].to_vec(),
                current: format!("{} {}", s.text, a.text),
                rival: a.text.clone(),
                support: 0,
                reason: "Tiny unmatched letter before two confirmed words. Check the scan.",
            });
        }
    }
}

mod navigation;
mod phrases;
pub(in crate::studio) use phrases::plausible_reading;

/// Manual questions in page and slot order. All passes share the limit and
/// preference for distinct forms.
pub(in crate::studio) fn recovery(map: &SourceMap) -> Vec<Recovery> {
    let mut out = prose_recovery(map);
    speck_recovery(map, &mut out);
    index_recovery(map, &mut out);
    isbn_recovery(map, &mut out);
    navigation::collect(map, &mut out);
    let order = |a: &Recovery, b: &Recovery| (a.page, &a.words).cmp(&(b.page, &b.words));
    out.sort_by(order);
    out.dedup_by(|a, b| a.page == b.page && a.words == b.words);
    if out.len() > MAX_RECOVERIES {
        let mut seen = HashMap::<String, u32>::new();
        let mut ranked: Vec<_> = out
            .into_iter()
            .map(|r| {
                let nth = seen.entry(r.current.clone()).or_default();
                *nth += 1;
                (*nth, r)
            })
            .collect();
        ranked.sort_by_key(|&(nth, _)| nth);
        ranked.truncate(MAX_RECOVERIES);
        out = ranked.into_iter().map(|(_, r)| r).collect();
        out.sort_by(order);
    }
    out
}
