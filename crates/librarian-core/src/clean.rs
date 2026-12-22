//! Word-for-word alignment of a text with an edited version of it. The
//! editor uses it to tell a check round what changed in each line and to
//! count the changes of a job. It decides nothing.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// replaced, respelled, joined, removed or inserted.
    pub kind: String,
    pub before: String,
    pub after: String,
}

/// What a response did to its source, counted in words. Every source word is
/// in exactly one of kept, respelled, joined, replaced, fillers_removed,
/// repeats_removed and removed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ledger {
    pub measured: bool,
    pub source_words: u32,
    pub output_words: u32,
    pub kept: u32,
    /// Changed to a similar spelling: a scanning or hearing error repaired.
    pub respelled: u32,
    /// Split or run-together words put right.
    pub joined: u32,
    /// Changed to a different word.
    pub replaced: u32,
    pub fillers_removed: u32,
    /// Removed words whose run stands elsewhere in the output.
    pub repeats_removed: u32,
    pub removed: u32,
    pub inserted: u32,
    pub longest_removed: u32,
    pub longest_inserted: u32,
    pub numbers_lost: Vec<String>,
    pub numbers_added: Vec<String>,
    pub changes: Vec<Change>,
}

impl Ledger {
    pub fn accounted(&self) -> bool {
        self.kept
            + self.respelled
            + self.joined
            + self.replaced
            + self.fillers_removed
            + self.repeats_removed
            + self.removed
            == self.source_words
    }
    pub fn add(&mut self, other: &Ledger) {
        self.measured |= other.measured;
        self.source_words += other.source_words;
        self.output_words += other.output_words;
        self.kept += other.kept;
        self.respelled += other.respelled;
        self.joined += other.joined;
        self.replaced += other.replaced;
        self.fillers_removed += other.fillers_removed;
        self.repeats_removed += other.repeats_removed;
        self.removed += other.removed;
        self.inserted += other.inserted;
        self.longest_removed = self.longest_removed.max(other.longest_removed);
        self.longest_inserted = self.longest_inserted.max(other.longest_inserted);
    }
}

struct Token {
    /// Lower-case letters and digits only.
    key: String,
    start: usize,
    end: usize,
}

fn tokens(text: &str) -> Vec<Token> {
    let mut result: Vec<Token> = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (at, ch) = chars[i];
        if !ch.is_alphanumeric() {
            i += 1;
            continue;
        }
        let mut key = String::new();
        let mut end = at;
        while i < chars.len() {
            let (at, ch) = chars[i];
            let digit_before = key.chars().next_back().is_some_and(|c| c.is_ascii_digit());
            let next = chars.get(i + 1).map(|c| c.1);
            if ch.is_alphanumeric() {
                key.extend(ch.to_lowercase());
            } else if ch == '\u{d7}' && digit_before {
                // 2× and 2x are one token.
                key.push('x');
            } else if matches!(ch, '\'' | '\u{2019}') && next.is_some_and(char::is_alphanumeric) {
                // don't and don’t are one word.
            } else if matches!(ch, ',' | '.')
                && digit_before
                && next.is_some_and(|c| c.is_ascii_digit())
            {
                // 1,000 and 1000 are one number.
            } else {
                break;
            }
            end = at + ch.len_utf8();
            i += 1;
        }
        result.push(Token {
            key,
            start: at,
            end,
        });
    }
    result
}

const FILLERS: &[&str] = &["um", "uh", "er", "erm", "ah", "hmm", "mm", "uhh", "umm"];
const FILLER_PAIRS: &[(&str, &str)] = &[
    ("you", "know"),
    ("i", "mean"),
    ("sort", "of"),
    ("kind", "of"),
];
const FILLER_WORDS: &[&str] = &[
    "like",
    "so",
    "right",
    "well",
    "okay",
    "ok",
    "actually",
    "basically",
];

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut previous = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let value = (previous + cost).min(row[j] + 1).min(row[j - 1] + 1);
            previous = row[j];
            row[j] = value;
        }
    }
    row[b.len()]
}

fn similar(a: &str, b: &str) -> bool {
    let longest = a.chars().count().max(b.chars().count());
    longest > 0 && distance(a, b) * 5 <= longest * 2
}

fn contains_run(haystack: &[Token], needle: &[&Token]) -> bool {
    haystack.len() >= needle.len()
        && haystack
            .windows(needle.len())
            .any(|w| w.iter().zip(needle).all(|(a, b)| a.key == b.key))
}

/// Align source and output word by word and classify every difference.
pub fn account(source: &str, output: &str) -> Ledger {
    let a = tokens(source);
    let b = tokens(output);
    let mut ledger = Ledger {
        source_words: a.len() as u32,
        output_words: b.len() as u32,
        ..Default::default()
    };
    let mut prefix = 0;
    while prefix < a.len() && prefix < b.len() && a[prefix].key == b[prefix].key {
        prefix += 1;
    }
    let mut suffix = 0;
    while suffix < a.len() - prefix
        && suffix < b.len() - prefix
        && a[a.len() - 1 - suffix].key == b[b.len() - 1 - suffix].key
    {
        suffix += 1;
    }
    let (n, m) = (a.len() - prefix - suffix, b.len() - prefix - suffix);
    if n.saturating_mul(m) > 16_000_000 {
        // Too large to align. The caller treats an unmeasured account as a refusal.
        return ledger;
    }
    ledger.measured = true;
    ledger.kept = (prefix + suffix) as u32;
    let width = m + 1;
    let mut table = vec![0u32; (n + 1) * width];
    for (j, cell) in table.iter_mut().enumerate().take(m + 1) {
        *cell = j as u32;
    }
    for i in 1..=n {
        table[i * width] = i as u32;
        for j in 1..=m {
            let same = a[prefix + i - 1].key == b[prefix + j - 1].key;
            let diagonal = table[(i - 1) * width + j - 1] + u32::from(!same);
            let up = table[(i - 1) * width + j] + 1;
            let left = table[i * width + j - 1] + 1;
            table[i * width + j] = diagonal.min(up).min(left);
        }
    }
    // Walk back, collecting runs of differences between matched words.
    let mut hunks: Vec<(Vec<usize>, Vec<usize>)> = Vec::new();
    let (mut i, mut j) = (n, m);
    let mut open: Option<(Vec<usize>, Vec<usize>)> = None;
    while i > 0 || j > 0 {
        let here = table[i * width + j];
        let same = i > 0 && j > 0 && a[prefix + i - 1].key == b[prefix + j - 1].key;
        if same && here == table[(i - 1) * width + j - 1] {
            if let Some(hunk) = open.take() {
                hunks.push(hunk);
            }
            ledger.kept += 1;
            i -= 1;
            j -= 1;
            continue;
        }
        let hunk = open.get_or_insert_with(Default::default);
        if i > 0 && j > 0 && here == table[(i - 1) * width + j - 1] + 1 {
            hunk.0.push(prefix + i - 1);
            hunk.1.push(prefix + j - 1);
            i -= 1;
            j -= 1;
        } else if i > 0 && here == table[(i - 1) * width + j] + 1 {
            hunk.0.push(prefix + i - 1);
            i -= 1;
        } else {
            hunk.1.push(prefix + j - 1);
            j -= 1;
        }
    }
    hunks.extend(open);
    let text_of = |text: &str, tokens: &[Token], ids: &[usize]| -> String {
        match (ids.first(), ids.last()) {
            (Some(&first), Some(&last)) => text[tokens[first].start..tokens[last].end].to_owned(),
            _ => String::new(),
        }
    };
    fn note(ledger: &mut Ledger, kind: &str, before: String, after: String) {
        if ledger.changes.len() < 60 {
            ledger.changes.push(Change {
                kind: kind.into(),
                before,
                after,
            });
        }
    }
    for (mut from, mut to) in hunks.into_iter().rev() {
        from.reverse();
        to.reverse();
        let key = |tokens: &[Token], ids: &[usize]| -> String {
            ids.iter().map(|&k| tokens[k].key.as_str()).collect()
        };
        // A run of source words with nothing in their place.
        let dropped = |ledger: &mut Ledger, ids: &[usize]| {
            let mut plain: Vec<usize> = Vec::new();
            let mut k = 0;
            while k < ids.len() {
                let id = ids[k];
                let word = a[id].key.as_str();
                let pair = ids.get(k + 1).is_some_and(|&next| {
                    next == id + 1 && FILLER_PAIRS.contains(&(word, a[next].key.as_str()))
                });
                let stutter = (id > 0 && a[id - 1].key == word)
                    || a.get(id + 1).is_some_and(|next| next.key == word);
                if pair {
                    ledger.fillers_removed += 2;
                    k += 2;
                } else if FILLERS.contains(&word) || FILLER_WORDS.contains(&word) || stutter {
                    ledger.fillers_removed += 1;
                    k += 1;
                } else {
                    plain.push(id);
                    k += 1;
                }
            }
            if plain.is_empty() {
                return;
            }
            let run: Vec<&Token> = plain.iter().map(|&k| &a[k]).collect();
            if run.len() >= 3 && contains_run(&b, &run) {
                ledger.repeats_removed += run.len() as u32;
                return;
            }
            ledger.removed += run.len() as u32;
            ledger.longest_removed = ledger.longest_removed.max(run.len() as u32);
            note(
                ledger,
                "removed",
                text_of(source, &a, &plain),
                String::new(),
            );
        };
        let added = |ledger: &mut Ledger, ids: &[usize]| {
            if ids.is_empty() {
                return;
            }
            ledger.inserted += ids.len() as u32;
            ledger.longest_inserted = ledger.longest_inserted.max(ids.len() as u32);
            if ids.len() >= 2 {
                note(ledger, "inserted", String::new(), text_of(output, &b, ids));
            }
        };
        if to.is_empty() {
            dropped(&mut ledger, &from);
            continue;
        }
        if from.is_empty() {
            added(&mut ledger, &to);
            continue;
        }
        // A difference often mixes one repaired word with removed debris beside
        // it. Find the part of the source run that the output run repairs.
        let target = key(&b, &to);
        let mut matched: Option<(usize, usize, bool)> = None;
        'search: for exact in [true, false] {
            for size in (1..=from.len().min(to.len() + 2)).rev() {
                for at in 0..=from.len() - size {
                    let candidate = key(&a, &from[at..at + size]);
                    if (exact && candidate == target) || (!exact && similar(&candidate, &target)) {
                        matched = Some((at, size, exact));
                        break 'search;
                    }
                }
            }
        }
        if let Some((at, size, exact)) = matched {
            let kind = if exact && (size != 1 || to.len() != 1) {
                ledger.joined += size as u32;
                "joined"
            } else {
                ledger.respelled += size as u32;
                "respelled"
            };
            note(
                &mut ledger,
                kind,
                text_of(source, &a, &from[at..at + size]),
                text_of(output, &b, &to),
            );
            dropped(&mut ledger, &from[..at]);
            dropped(&mut ledger, &from[at + size..]);
            continue;
        }
        let paired = from.len().min(to.len());
        ledger.replaced += paired as u32;
        note(
            &mut ledger,
            "replaced",
            text_of(source, &a, &from),
            text_of(output, &b, &to),
        );
        if from.len() > paired {
            let extra = (from.len() - paired) as u32;
            ledger.removed += extra;
            ledger.longest_removed = ledger.longest_removed.max(extra);
        }
        if to.len() > paired {
            let extra = (to.len() - paired) as u32;
            ledger.inserted += extra;
            ledger.longest_inserted = ledger.longest_inserted.max(extra);
        }
    }
    // Numbers are compared as a multiset: a digit string may move, not vanish.
    let numbers = |tokens: &[Token]| -> Vec<String> {
        let mut list: Vec<String> = tokens
            .iter()
            .filter(|t| t.key.chars().any(|c| c.is_ascii_digit()))
            .map(|t| t.key.clone())
            .collect();
        list.sort();
        list
    };
    let (mut lost, mut added) = (numbers(&a), numbers(&b));
    let mut k = 0;
    while k < lost.len() {
        if let Some(at) = added.iter().position(|n| *n == lost[k]) {
            added.remove(at);
            lost.remove(k);
        } else {
            k += 1;
        }
    }
    lost.truncate(20);
    added.truncate(20);
    ledger.numbers_lost = lost;
    ledger.numbers_added = added;
    ledger
}
