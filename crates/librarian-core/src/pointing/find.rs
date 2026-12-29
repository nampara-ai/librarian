//! Candidates for one value: where a field's caption stands on the page and
//! which printed words the caption points to.
use super::{
    habits::Habits,
    near::{self, Meaning},
    number,
    shape::{Field, Kind},
    sheet::{Sheet, Vocabulary, bottom, right, union},
    text,
    value::{self, Sort},
};
use crate::layout::Rect;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

/// Where a value stands relative to its caption.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// After the caption in the same run of words.
    Inline,
    /// The next run on the same line.
    Right,
    /// The run under the caption.
    Below,
    /// A mark in front of the caption.
    Before,
    /// A cell of a table, found by its row or column.
    Cell,
    /// A title, heading or caption of the document itself.
    Heading,
    /// The place that a form provides for the answer.
    Box,
    /// A part of a postal address, known by its form.
    Address,
    /// The place where a corrected copy of the form holds the value.
    Learned,
}

/// Words of the longest caption that a description may quote.
const PHRASE: usize = 40;

pub const FEATURES: usize = 26;
pub type Features = [f32; FEATURES];
pub const NAMES: [&str; FEATURES] = [
    "bias",
    "likeness",
    "cover",
    "clean",
    "quoted",
    "starts",
    "colon",
    "ends",
    "inline",
    "right",
    "below",
    "before",
    "distance",
    "fit",
    "crowded",
    "avoid",
    "sample",
    "late",
    "runs_on",
    "twin",
    "section",
    "other_caption",
    "echo",
    "boxed",
    "against_box",
    "near",
];

/// A phrase that may be printed as the caption of a field.
struct Phrase {
    tokens: Vec<(usize, f32)>,
    /// Quoted by the schema or given as a title, not derived from the key.
    quoted: bool,
    trust: f32,
}

pub struct Wanted<'a> {
    pub field: &'a Field,
    pub sort: Sort,
    phrases: Vec<Phrase>,
    avoid: Vec<Phrase>,
    sections: Vec<Phrase>,
    samples: Vec<String>,
    meaning: Option<Meaning>,
    /// The value may stand on several lines.
    block: bool,
    /// The value must hold a digit.
    pub measured: bool,
    /// Whose value it is, as a schema token, where others have one too: the
    /// operator of operator_zip beside tenant_zip.
    whose: Option<usize>,
    /// The name does not ask for another paper that this one refers to.
    own: bool,
}

pub struct Lens<'a> {
    pub wanted: Vec<Wanted<'a>>,
    /// Likeness of every schema token to every token of the document.
    rows: Vec<BTreeMap<u32, f32>>,
}

/// One occurrence of a caption.
#[derive(Clone)]
pub struct Site {
    pub sheet: usize,
    pub words: Vec<usize>,
    pub likeness: f32,
    cover: f32,
    clean: f32,
    quoted: bool,
    starts: bool,
    pub colon: bool,
    ends: bool,
    /// The same run of words goes on after the caption without a separator.
    runs_on: bool,
    section: bool,
    avoid: f32,
    near: f32,
    /// The form prints the number that the key names, and the words of the key.
    pub sealed: bool,
    /// Words behind the caption that only say its rate: VAT 15% on fees.
    remark: usize,
}

impl Site {
    /// Count the words behind the caption that name a rate, and what it is taken of.
    /// They are no value of a field that asks for the amount.
    fn rate(&mut self, sheet: &Sheet) {
        const OF: &[&str] = &["on", "of", "auf", "von", "sur", "de", "su", "op"];
        let last = *self.words.last().expect("a site holds words");
        let end = sheet.segments[sheet.words[last].segment].words.end;
        let print = |w: usize| sheet.words[w].text.as_str();
        let low = |w: usize| print(w).to_lowercase();
        let mut seen = false;
        let mut w = last + 1;
        while w < end {
            let figures = print(w).contains(|c: char| c.is_ascii_digit());
            let mark = w + 1 < end && print(w + 1).trim_start_matches('.').starts_with('%');
            if print(w).contains('%') || figures && mark {
                seen = true;
                w += 1 + usize::from(!print(w).contains('%'));
            } else if figures && seen && OF.contains(&low(w - 1).as_str()) {
                w += 1;
            } else if figures || value::sign(print(w)) && print(w) != "(" {
                break;
            } else if seen || matches!(low(w).as_str(), "@" | "at" | "(" | "à" | "zu" | ":") {
                w += 1;
            } else {
                break;
            }
        }
        if seen {
            self.remark = w - last - 1;
            self.colon |= sheet.words[w - 1].colon;
            self.ends |= w == end;
            self.runs_on = false;
        }
    }
}

#[derive(Clone)]
pub struct Candidate {
    pub field: usize,
    pub site: Site,
    /// Empty when the caption stands there with no value.
    pub value: Vec<usize>,
    pub place: Place,
    pub features: Features,
}

impl Lens<'_> {
    /// Every field comes with the names of the objects around it.
    pub fn new<'a>(fields: &[(&'a Field, Vec<&str>)], vocabulary: &Vocabulary) -> Lens<'a> {
        let mut ids: BTreeMap<String, usize> = BTreeMap::new();
        let mut names: Vec<String> = Vec::new();
        let mut id = |t: String, names: &mut Vec<String>| {
            *ids.entry(t).or_insert_with_key(|t| {
                names.push(t.clone());
                names.len() - 1
            })
        };
        // A token shared by most keys of an object says little about any one of them.
        let mut shared: BTreeMap<String, usize> = BTreeMap::new();
        for (f, _) in fields {
            let mut seen = text::tokens(&f.name);
            seen.sort();
            seen.dedup();
            for t in seen {
                *shared.entry(t).or_default() += 1;
            }
        }
        let weight = |t: &str| -> f32 {
            if text::light(t) {
                return 0.12;
            }
            let share = shared.get(t).copied().unwrap_or(0) as f32 / fields.len().max(1) as f32;
            let vague = [
                "value",
                "information",
                "field",
                "data",
                "detail",
                "text",
                "box",
                "line",
                "section",
                "form",
                "identifier",
            ]
            .contains(&t);
            (1. - 0.6 * share) * if vague { 0.45 } else { 1. }
        };
        let wanted = fields
            .iter()
            .map(|(field, path)| {
                let field: &'a Field = field;
                let context: Vec<String> = path.iter().flat_map(|p| text::tokens(p)).collect();
                let mut phrase = |s: &str, quoted: bool, names: &mut Vec<String>| {
                    let mut all: Vec<(usize, f32)> = Vec::new();
                    for t in text::tokens(s) {
                        let w = weight(&t);
                        let i = id(t, names);
                        if !all.iter().any(|a| a.0 == i) {
                            all.push((i, w));
                        }
                    }
                    if !quoted {
                        for t in &context {
                            let i = id(t.clone(), names);
                            if !all.iter().any(|a| a.0 == i) {
                                all.push((i, 0.25));
                            }
                        }
                    }
                    Phrase {
                        tokens: all,
                        quoted,
                        trust: if quoted { 1. } else { 0.97 },
                    }
                };
                let mut phrases: Vec<Phrase> = field
                    .captions
                    .iter()
                    .enumerate()
                    .map(|(i, c)| phrase(c, i > 0, &mut names))
                    .collect();
                // A quotation that shares no word with the key may be an example or a
                // remark. It counts, but less than the key itself.
                let key: Vec<usize> = phrases
                    .first()
                    .map(|p| p.tokens.iter().filter(|t| t.1 > 0.2).map(|t| t.0).collect())
                    .unwrap_or_default();
                for p in phrases.iter_mut().skip(1) {
                    if !p.tokens.iter().any(|t| key.contains(&t.0)) {
                        p.trust = 0.8;
                    }
                }
                for other in text::also(&field.name) {
                    let mut own = phrase(other, true, &mut names);
                    (own.quoted, own.trust) = (false, 0.85);
                    phrases.push(own);
                }
                for l in &field.learned {
                    let mut own = phrase(&l.caption, true, &mut names);
                    own.trust = l.trust;
                    // Nothing in a caption that was seen to name the field is vague.
                    for t in own.tokens.iter_mut().filter(|t| t.1 > 0.12) {
                        t.1 = 1.;
                    }
                    phrases.push(own);
                }
                phrases.retain(|p| p.tokens.iter().any(|t| t.1 > 0.2) && p.tokens.len() <= PHRASE);
                let avoid = field
                    .avoid
                    .iter()
                    .map(|c| phrase(c, true, &mut names))
                    .filter(|p| !p.tokens.is_empty() && p.tokens.len() <= PHRASE)
                    .collect();
                let sections = field
                    .sections
                    .iter()
                    .map(|c| phrase(c, true, &mut names))
                    .collect();
                Wanted {
                    field,
                    sections,
                    sort: value::expected(field),
                    phrases,
                    avoid,
                    samples: field.examples.iter().map(|e| outline(e)).collect(),
                    meaning: near::meaning(&field.name),
                    measured: value::measured(field),
                    whose: None,
                    own: !text::tokens(&field.name)
                        .iter()
                        .any(|t| REFERS.contains(&t.as_str())),
                    block: field.leaf()
                        && matches!(field.kind, Kind::Text)
                        && text::tokens(&field.name)
                            .last()
                            .is_some_and(|t| t == "address"),
                }
            })
            .collect();
        let mut wanted: Vec<Wanted<'a>> = wanted;
        // Keys that end alike and begin with different parties.
        let halves: Vec<Option<(String, String)>> = fields
            .iter()
            .map(|(f, path)| {
                let mut name = text::tokens(&f.name);
                let mut around = path
                    .iter()
                    .rev()
                    .flat_map(|p| text::tokens(p).into_iter().next());
                let party = match around.find(|t| t != "address") {
                    Some(p) => p,
                    None if name.len() >= 2 => name.remove(0),
                    None => return None,
                };
                Some((party, name.join(" ")))
            })
            .collect();
        for (i, half) in halves.iter().enumerate() {
            let Some((party, rest)) = half else { continue };
            let other = |h: &(String, String)| h.1 == *rest && h.0 != *party;
            if party.len() > 2 && halves.iter().flatten().any(other) {
                wanted[i].whose = Some(id(party.clone(), &mut names));
            }
        }
        let mut starting: BTreeMap<char, Vec<u32>> = BTreeMap::new();
        for (i, name) in vocabulary.names.iter().enumerate() {
            if let Some(c) = name.chars().next() {
                starting.entry(c).or_default().push(i as u32);
            }
        }
        let rows = names
            .iter()
            .map(|name| {
                let same = name.chars().next().and_then(|c| starting.get(&c));
                same.into_iter()
                    .flatten()
                    .map(|&v| (v, text::alike(name, &vocabulary.names[v as usize])))
                    .filter(|x| x.1 > 0.55)
                    .collect()
            })
            .collect();
        Lens { wanted, rows }
    }

    fn like(&self, wanted: usize, printed: u32) -> f32 {
        self.rows[wanted].get(&printed).copied().unwrap_or(0.)
    }

    /// Cover of a phrase by printed tokens and how much of the print it explains.
    fn compare(
        &self,
        phrase: &Phrase,
        printed: &[u32],
        context: &[u32],
        vocabulary: &Vocabulary,
    ) -> (f32, f32) {
        let (mut covered, mut inside, mut all) = (0., 0., 0.);
        for &(t, w) in &phrase.tokens {
            let here = printed.iter().map(|&p| self.like(t, p)).fold(0., f32::max);
            let near = context.iter().map(|&p| self.like(t, p)).fold(0., f32::max);
            covered += w * here.max(0.65 * near);
            inside += w * here;
            all += w;
        }
        let (mut explained, mut whole) = (0., 0.);
        for &p in printed {
            let name = vocabulary.names[p as usize].as_str();
            let w = if text::light(name) {
                0.12
            } else if name.len() <= 2 && name.bytes().all(|b| b.is_ascii_alphanumeric()) {
                0.3
            } else {
                1.
            };
            explained += w * phrase
                .tokens
                .iter()
                .map(|&(t, _)| self.like(t, p))
                .fold(0., f32::max);
            whole += w;
        }
        if all <= 0. || whole <= 0. || inside / all < 0.25 {
            return (0., 0.);
        }
        (covered / all, explained / whole)
    }

    /// Whether a caption says everything the key asks for but the party: ZIP.
    fn rest(&self, field: usize, party: usize, sheet: &Sheet, words: &[usize]) -> bool {
        let printed = || words.iter().flat_map(|&w| &sheet.words[w].tokens);
        let said = |t: usize| printed().any(|&p| self.like(t, p) >= 0.8);
        self.wanted[field].phrases.first().is_some_and(|key| {
            let own = || key.tokens.iter().filter(|t| t.0 != party && t.1 > 0.25);
            own().next().is_some() && own().all(|t| said(t.0))
        })
    }

    /// For every run of a page, the party whose part of the page it stands in: that
    /// of the nearest title above it and not to its right.
    fn parties(&self, sheet: &Sheet, vocabulary: &Vocabulary) -> Vec<Option<usize>> {
        let mut all: Vec<usize> = self.wanted.iter().filter_map(|w| w.whose).collect();
        all.sort_unstable();
        all.dedup();
        if all.len() < 2 {
            return vec![None; sheet.segments.len()];
        }
        // What the keys ask for is a caption and no title: Operator Name.
        let asked = |p: u32| {
            self.wanted.iter().any(|w| {
                w.phrases.first().is_some_and(|f| {
                    f.tokens
                        .iter()
                        .any(|&(t, n)| n > 0.2 && Some(t) != w.whose && self.like(t, p) >= 0.9)
                })
            })
        };
        let mut titles: Vec<(usize, f32, usize)> = Vec::new();
        for s in &sheet.segments {
            let tokens: Vec<u32> = sheet.words[s.words.clone()]
                .iter()
                .flat_map(|w| w.tokens.iter().copied())
                .filter(|&t| !text::light(&vocabulary.names[t as usize]))
                .collect();
            if tokens.is_empty() || tokens.len() > 3 {
                continue;
            }
            let party = all
                .iter()
                .find(|&&p| tokens.iter().any(|&t| self.like(p, t) >= 0.9));
            if let Some(&party) = party
                && !tokens
                    .iter()
                    .any(|&t| self.like(party, t) < 0.9 && asked(t))
            {
                titles.push((s.line, s.bbox.x, party));
            }
        }
        sheet
            .segments
            .iter()
            .map(|s| {
                titles
                    .iter()
                    .filter(|t| t.0 < s.line && s.line - t.0 <= 30 && t.1 <= s.bbox.x + 2. * s.size)
                    .max_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
                    .map(|t| t.2)
            })
            .collect()
    }

    /// Likeness of a whole printed name, such as the header of a column.
    pub fn header(
        &self,
        field: usize,
        printed: &[u32],
        context: &[u32],
        vocabulary: &Vocabulary,
    ) -> f32 {
        let wanted = &self.wanted[field];
        let of = |p: &Phrase| {
            let (cover, clean) = self.compare(p, printed, context, vocabulary);
            blend(cover, clean) * p.trust
        };
        let mut best = wanted.phrases.iter().map(of).fold(0., f32::max);
        // 28. Field Name.
        let said = printed.first().and_then(|&t| {
            let name = &vocabulary.names[t as usize];
            let digit = name.bytes().next().is_some_and(|b| b.is_ascii_digit());
            digit.then_some(name)
        });
        if let (Some(own), Some(said)) = (&wanted.field.number.item, said) {
            if own == said {
                best = 1. - (1. - best) * 0.9;
            } else {
                best *= 0.97;
            }
        }
        let rival = wanted.avoid.iter().map(of).fold(0., f32::max);
        if rival > best { best * 0.6 } else { best }
    }

    /// Runs that carry the number of a field and none of its words.
    fn numbered(
        &self,
        sheets: &[Sheet],
        labels: &[BTreeMap<usize, String>],
        parts: &[Vec<Option<String>>],
        vocabulary: &Vocabulary,
    ) -> Vec<(usize, Site)> {
        let mut out = Vec::new();
        for (f, wanted) in self.wanted.iter().enumerate() {
            let number = &wanted.field.number;
            let keyed = number.firm && wanted.field.leaf();
            let Some(item) = number.item.as_ref().filter(|_| keyed) else {
                continue;
            };
            let fits = |at: usize, s: usize| match (&number.part, &parts[at][s]) {
                (Some(own), Some(said)) => own == said,
                _ => true,
            };
            let all: Vec<(usize, usize)> = labels
                .iter()
                .enumerate()
                .flat_map(|(at, l)| l.iter().map(move |(s, n)| (at, *s, n)))
                .filter(|&(at, s, n)| n == item && fits(at, s))
                .map(|(at, s, _)| (at, s))
                .collect();
            let sure = match all.len() {
                0 => continue,
                1 => 0.65,
                _ => 0.5,
            };
            let own: Vec<String> = wanted
                .field
                .captions
                .first()
                .map(|c| text::tokens(c))
                .unwrap_or_default();
            for (at, s) in all.into_iter().take(4) {
                let sheet = &sheets[at];
                let words: Vec<usize> = sheet.caption(s).collect();
                let last = &sheet.words[*words.last().expect("a segment holds words")];
                let said: Vec<&str> = words
                    .iter()
                    .flat_map(|&w| &sheet.words[w].tokens)
                    .map(|&t| vocabulary.names[t as usize].as_str())
                    .collect();
                let mut asked = own.iter().filter(|t| !text::light(t)).peekable();
                let named = asked.peek().is_some() && asked.all(|t| said.contains(&t.as_str()));
                let sure = if named { 0.95 } else { sure };
                out.push((
                    f,
                    Site {
                        sheet: at,
                        likeness: sure,
                        cover: sure,
                        clean: sure,
                        quoted: false,
                        starts: true,
                        colon: last.colon,
                        ends: true,
                        runs_on: false,
                        section: false,
                        avoid: 0.,
                        near: 0.,
                        sealed: named,
                        remark: 0,
                        words,
                    },
                ));
            }
        }
        out
    }

    /// How much of a run of words the captions of one field explain, when the run
    /// names a fair part of them.
    fn explains(&self, field: usize, printed: &[u32], vocabulary: &Vocabulary) -> f32 {
        let of = |p: &Phrase| match self.compare(p, printed, &[], vocabulary) {
            (cover, clean) if cover >= 0.4 => clean,
            _ => 0.,
        };
        self.wanted[field].phrases.iter().map(of).fold(0., f32::max)
    }

    /// Nearness of meaning between a field and printed words.
    fn near(&self, field: usize, sheet: &Sheet, words: &[usize]) -> f32 {
        let printed = words
            .iter()
            .map(|&w| sheet.words[w].text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        match (&self.wanted[field].meaning, near::meaning(&printed)) {
            (Some(a), Some(b)) => near::near(a, &b).max(0.),
            _ => 0.,
        }
    }

    /// The caption of a form's own place as the caption of a field.
    fn boxed(
        &self,
        field: usize,
        at: usize,
        sheet: &Sheet,
        pair: &super::sheet::Pair,
        vocabulary: &Vocabulary,
    ) -> Option<Site> {
        let printed: Vec<u32> = pair
            .caption
            .iter()
            .flat_map(|&w| sheet.words[w].tokens.iter().copied())
            .collect();
        let (wanted, mut best) = (&self.wanted[field], None::<Site>);
        for phrase in &wanted.phrases {
            let (cover, clean) = self.compare(phrase, &printed, &pair.section, vocabulary);
            let likeness = blend(cover, clean) * phrase.trust;
            if likeness >= 0.5 && best.as_ref().is_none_or(|b| likeness > b.likeness) {
                best = Some(Site {
                    sheet: at,
                    words: pair.caption.clone(),
                    likeness,
                    cover,
                    clean,
                    quoted: phrase.quoted,
                    starts: true,
                    colon: false,
                    ends: true,
                    runs_on: false,
                    section: wanted
                        .sections
                        .iter()
                        .any(|p| self.compare(p, &pair.section, &[], vocabulary).0 >= 0.8),
                    avoid: wanted
                        .avoid
                        .iter()
                        .map(|p| self.compare(p, &printed, &[], vocabulary))
                        .map(|(a, b)| blend(a, b))
                        .fold(0., f32::max),
                    near: self.near(field, sheet, &pair.caption),
                    sealed: false,
                    remark: 0,
                });
            }
        }
        best
    }

    /// Every place on a sheet where the caption of a field may stand, best first.
    fn sites(&self, field: usize, at: usize, sheet: &Sheet, vocabulary: &Vocabulary) -> Vec<Site> {
        let wanted = &self.wanted[field];
        let mut out: Vec<Site> = Vec::new();
        for (s, segment) in sheet.segments.iter().enumerate() {
            let context: Vec<u32> = self.context(sheet, s);
            let below = stacked(sheet, s);
            let mut units: Vec<Vec<usize>> = vec![segment.words.clone().collect()];
            if let Some(b) = below {
                units.push(
                    segment
                        .words
                        .clone()
                        .chain(sheet.segments[b].words.clone())
                        .collect(),
                );
            }
            let mut best: Option<Site> = None;
            // The same caption without the words after its last known one: they may
            // be the value. Permit Type Original.
            let mut short: Option<Site> = None;
            for (stacked, unit) in units.iter().enumerate() {
                for phrase in &wanted.phrases {
                    let hit = |w: usize| {
                        phrase.tokens.iter().any(|&(t, weight)| {
                            weight > 0.2
                                && sheet.words[w].tokens.iter().any(|&p| self.like(t, p) > 0.)
                        })
                    };
                    let hits: Vec<usize> = (0..unit.len()).filter(|&i| hit(unit[i])).collect();
                    // A sentence for a caption is looked for as a whole.
                    let long = phrase.tokens.len() > 12;
                    let starts_at = if long { 2 } else { usize::MAX };
                    for (n, &from) in hits.iter().enumerate().take(starts_at) {
                        // A caption may go on after its last known word: up to a colon,
                        // or to the end of the run.
                        let last_hit = *hits.last().unwrap_or(&from);
                        let end = (from..unit.len())
                            .find(|&i| sheet.words[unit[i]].colon)
                            .unwrap_or(unit.len() - 1);
                        let reach = phrase.tokens.len().max(12);
                        let whole = (end >= last_hit && end - from <= reach).then_some(end);
                        let ends_at = if long { hits.len() - 1 } else { n };
                        for &to in hits[ends_at.max(n)..].iter().chain(whole.iter()) {
                            if to - from > phrase.tokens.len() + 4 && Some(to) != whole {
                                continue;
                            }
                            let mut to = to;
                            // Joining words that belong to the caption: Reason for.
                            while to + 1 < unit.len() && !sheet.words[unit[to]].colon {
                                let next = &sheet.words[unit[to + 1]].tokens;
                                let known = |p: &u32| {
                                    phrase.tokens.iter().any(|&(t, _)| self.like(t, *p) >= 1.)
                                };
                                if next.is_empty() || !next.iter().all(known) {
                                    break;
                                }
                                to += 1;
                            }
                            // The stacked unit must use both of its lines.
                            if stacked == 1
                                && (unit[from] >= segment.words.end || unit[to] < segment.words.end)
                            {
                                continue;
                            }
                            // A colon inside a window separates a caption from its value.
                            if unit[from..to].iter().any(|&w| sheet.words[w].colon) {
                                continue;
                            }
                            let printed: Vec<u32> = unit[from..=to]
                                .iter()
                                .flat_map(|&w| sheet.words[w].tokens.iter().copied())
                                .collect();
                            let (cover, clean) =
                                self.compare(phrase, &printed, &context, vocabulary);
                            let likeness = blend(cover, clean) * phrase.trust;
                            if likeness < 0.5 {
                                continue;
                            }
                            let lead = |w: usize| {
                                let t = &sheet.words[w].text;
                                t.len() <= 4 && t.bytes().any(|b| b.is_ascii_digit())
                                    || !t.chars().any(char::is_alphanumeric)
                            };
                            let starts = unit[..from].iter().all(|&w| lead(w));
                            let after = unit.get(to + 1).map(|&w| &sheet.words[w]);
                            let last = &sheet.words[unit[to]];
                            let colon = last.colon
                                || after
                                    .is_some_and(|w| matches!(w.text.as_str(), ":" | "：" | "="));
                            let ends = after.is_none_or(|next| {
                                next.bold != last.bold || (next.size - last.size).abs() > 0.8
                            });
                            let runs_on = !colon
                                && !ends
                                && after.is_some_and(|w| {
                                    w.text.starts_with(|c: char| {
                                        c.is_alphabetic() || c == '(' || c == '/' || c == '&'
                                    })
                                });
                            let site = Site {
                                sheet: at,
                                words: unit[from..=to].to_vec(),
                                likeness,
                                cover,
                                clean,
                                quoted: phrase.quoted,
                                starts,
                                colon,
                                ends,
                                runs_on,
                                section: false,
                                avoid: 0.,
                                near: 0.,
                                sealed: false,
                                remark: 0,
                            };
                            let flag = |b: bool| f32::from(u8::from(b));
                            let rank = |s: &Site| {
                                s.likeness + 0.04 * flag(s.colon) + 0.03 * flag(s.starts)
                                    - 0.15 * flag(s.runs_on)
                            };
                            if unit[to] <= unit[last_hit]
                                && short
                                    .as_ref()
                                    .is_none_or(|b| site.likeness > b.likeness + 1e-4)
                            {
                                short = Some(site.clone());
                            }
                            if best.as_ref().is_none_or(|b| rank(&site) > rank(b) + 1e-4) {
                                best = Some(site);
                            }
                        }
                    }
                }
            }
            let short = short.filter(|s| {
                best.as_ref().is_some_and(|b| {
                    s.runs_on && s.words.last() < b.words.last() && s.likeness > b.likeness
                })
            });
            for mut site in best.into_iter().chain(short) {
                let printed: Vec<u32> = site
                    .words
                    .iter()
                    .flat_map(|&w| sheet.words[w].tokens.iter().copied())
                    .collect();
                site.avoid = wanted
                    .avoid
                    .iter()
                    .map(|p| {
                        let (cover, clean) = self.compare(p, &printed, &[], vocabulary);
                        blend(cover, clean)
                    })
                    .fold(0., f32::max);
                site.section = wanted
                    .sections
                    .iter()
                    .any(|p| self.compare(p, &context, &[], vocabulary).0 >= 0.8);
                out.push(site);
            }
        }
        for site in &mut out {
            site.near = self.near(field, sheet, &site.words);
        }
        // Captions that say the same in other words. They share no word with the
        // key, so they are only offered; the evidence has to come from elsewhere.
        if let Some(meaning) = &wanted.meaning {
            let mut close: Vec<(f32, usize)> = sheet
                .meanings
                .iter()
                .enumerate()
                .filter_map(|(s, m)| Some((near::near(meaning, m.as_ref()?), s)))
                .filter(|(n, s)| {
                    *n >= 0.4 && !out.iter().any(|o| sheet.words[o.words[0]].segment == *s)
                })
                .collect();
            close.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            for (near, s) in close.into_iter().take(5) {
                let words: Vec<usize> = sheet.caption(s).collect();
                let last = &sheet.words[*words.last().expect("a segment holds words")];
                out.push(Site {
                    sheet: at,
                    likeness: 0.,
                    cover: 0.,
                    clean: 0.,
                    quoted: false,
                    starts: true,
                    colon: last.colon,
                    ends: true,
                    runs_on: false,
                    section: false,
                    avoid: 0.,
                    near,
                    sealed: false,
                    remark: 0,
                    words,
                });
            }
        }
        out.sort_by(|a, b| {
            b.likeness
                .total_cmp(&a.likeness)
                .then(b.near.total_cmp(&a.near))
        });
        out.truncate(64);
        out
    }

    /// What stands around a segment and names its group: the heading above and
    /// the first words of the line.
    fn context(&self, sheet: &Sheet, segment: usize) -> Vec<u32> {
        let mut out: Vec<u32> = sheet.heading[segment]
            .map(|h| sheet.headings[h as usize].clone())
            .unwrap_or_default();
        let line = &sheet.lines[sheet.segments[segment].line];
        if line.start != segment {
            out.extend(
                sheet.segments[line.start]
                    .words
                    .clone()
                    .take(5)
                    .flat_map(|w| sheet.words[w].tokens.iter().copied()),
            );
        }
        out
    }
}

fn blend(cover: f32, clean: f32) -> f32 {
    if cover <= 0. || clean <= 0. {
        0.
    } else {
        cover.powf(0.6) * clean.powf(0.4)
    }
}

/// The segment that continues this one on the next line.
fn stacked(sheet: &Sheet, s: usize) -> Option<usize> {
    let a = &sheet.segments[s];
    if a.words.clone().last().is_some_and(|w| sheet.words[w].colon) {
        return None;
    }
    let line = sheet.lines.get(a.line + 1)?;
    line.clone().find(|&b| {
        let b = &sheet.segments[b];
        b.bbox.y - bottom(&a.bbox) < a.size * 0.7
            && (b.bbox.x - a.bbox.x).abs() < a.size * 0.8
            && (b.size - a.size).abs() < 1.
    })
}

/// Whether a text belongs to the form and not to its answers.
fn asked(printed: &str) -> bool {
    let words: Vec<String> = printed
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let both = words.len() == 2 && words.contains(&"yes".into()) && words.contains(&"no".into());
    let closed = printed.matches(')').count() > printed.matches('(').count();
    both || printed.ends_with('?') || closed && words.len() > 1
}

/// The outline of a value: letters a, digits 9, runs shortened.
fn outline(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars().take(40) {
        let c = if c.is_ascii_digit() {
            '9'
        } else if c.is_alphabetic() {
            'a'
        } else if c.is_whitespace() {
            ' '
        } else {
            c
        };
        if !(c == 'a' && out.ends_with('a')) {
            out.push(c);
        }
    }
    out
}

/// All candidates of all fields on all sheets.
pub fn candidates(
    lens: &Lens<'_>,
    sheets: &[Sheet],
    vocabulary: &Vocabulary,
    habits: &Habits,
) -> Vec<Candidate> {
    let mut sites: Vec<(usize, Site)> = Vec::new();
    for (at, sheet) in sheets.iter().enumerate() {
        for f in 0..lens.wanted.len() {
            if !lens.wanted[f].field.leaf() {
                continue;
            }
            for site in lens.sites(f, at, sheet, vocabulary) {
                sites.push((f, site));
            }
        }
    }
    // Words that are caption rather than value: under a good site of any field,
    // or up to a colon at the start of a segment.
    let mut taken: Vec<Vec<bool>> = sheets.iter().map(|s| vec![false; s.words.len()]).collect();
    for (_, site) in &sites {
        if site.likeness >= 0.8 && (site.colon || (site.starts && site.ends)) {
            for &w in &site.words {
                taken[site.sheet][w] = true;
            }
        }
    }
    for (sheet, taken) in sheets.iter().zip(&mut taken) {
        for segment in &sheet.segments {
            if let Some(c) = segment.words.clone().find(|&w| sheet.words[w].colon)
                && c - segment.words.start < 7
            {
                taken[segment.words.start..=c].fill(true);
            }
        }
    }
    for (sheet, taken) in sheets.iter().zip(&mut taken) {
        for segment in &sheet.segments {
            let words = segment.words.clone();
            if number::title(&sheet.words[words.clone()]) {
                taken[words].fill(true);
            }
        }
        let items = items(sheet);
        // A form numbers many of its captions. Fewer than that may be quantities.
        if items.len() >= 5 {
            for w in items {
                taken[w] = true;
            }
        }
    }
    let parties: Vec<Vec<Option<usize>>> =
        sheets.iter().map(|s| lens.parties(s, vocabulary)).collect();
    let labels: Vec<BTreeMap<usize, String>> = sheets
        .iter()
        .map(|s| number::labels(s, &items(s)))
        .collect();
    let parts = number::parts(sheets);
    let printed_parts: BTreeSet<&String> = parts.iter().flatten().flatten().collect();
    sites.extend(lens.numbered(sheets, &labels, &parts, vocabulary));
    let mut out = Vec::new();
    for (f, mut site) in sites {
        let sheet = &sheets[site.sheet];
        // Box 5 is no caption of the field that the schema calls Box 6.
        let segment = sheet.words[site.words[0]].segment;
        let wanted = &lens.wanted[f].field.number;
        // Another edition of the form may count otherwise, so the words decide.
        let (same, other) = if wanted.firm {
            (0.8, 0.92)
        } else {
            (0.9, 0.97)
        };
        if let (Some(own), Some(said)) = (&wanted.item, labels[site.sheet].get(&segment)) {
            if own == said {
                site.likeness = 1. - (1. - site.likeness) * same;
            } else {
                site.likeness *= other;
            }
        }
        if let (Some(own), Some(said)) = (&wanted.part, &parts[site.sheet][segment])
            && own != said
            && printed_parts.contains(own)
        {
            site.likeness *= 0.95;
        }
        // ZIP under Operator is the operator's, and not the tenant's.
        if let Some(own) = lens.wanted[f].whose
            && let Some(party) = parties[site.sheet][sheet.words[site.words[0]].segment]
            && !site.words.iter().any(|&w| {
                let tokens = &sheet.words[w].tokens;
                tokens.iter().any(|&t| lens.like(own, t) >= 0.9)
            })
        {
            if party == own {
                if lens.rest(f, own, sheet, &site.words) {
                    site.likeness = site.likeness.max(0.95 * site.clean);
                }
            } else {
                site.likeness *= 0.6;
            }
        }
        if lens.wanted[f].own && refers(sheet, &site) {
            site.likeness *= 0.6;
        }
        let paper = Paper {
            sheet,
            taken: &taken[site.sheet],
            habits,
        };
        if lens.wanted[f].sort == Sort::Money {
            site.rate(sheet);
        }
        for spot in regions(&paper, &site, lens.wanted[f].block) {
            let wanted = &lens.wanted[f];
            out.extend(candidate(f, wanted, &paper, &site, spot));
        }
    }
    for (at, sheet) in sheets.iter().enumerate() {
        for pair in &sheet.pairs {
            for f in (0..lens.wanted.len()).filter(|&f| lens.wanted[f].field.leaf()) {
                let mark = lens.wanted[f].sort == Sort::Mark;
                if pair.ticks && !mark && !matches!(lens.wanted[f].field.kind, Kind::Choice(_)) {
                    continue;
                }
                if let Some(site) = lens.boxed(f, at, sheet, pair, vocabulary) {
                    let free = vec![false; sheet.words.len()];
                    let paper = Paper {
                        sheet,
                        taken: &free,
                        habits,
                    };
                    let spot = Spot {
                        place: Place::Box,
                        words: pair.value.clone(),
                        distance: 0.,
                    };
                    out.extend(candidate(f, &lens.wanted[f], &paper, &site, spot));
                }
            }
        }
    }
    for c in &mut out {
        let sheet = &sheets[c.site.sheet];
        let tokens: Vec<u32> = c
            .value
            .iter()
            .flat_map(|&w| sheet.words[w].tokens.iter().copied())
            .collect();
        if !tokens.is_empty() && lens.wanted[c.field].sort != Sort::Mark {
            c.features[21] = (0..lens.wanted.len())
                .filter(|&f| f != c.field)
                .map(|f| lens.explains(f, &tokens, vocabulary))
                .fold(0., f32::max);
            c.features[22] = lens.explains(c.field, &tokens, vocabulary);
        }
        c.features[23] = f32::from(u8::from(c.place == Place::Box));
        // A form keeps an answer in the box of its caption: words of another box,
        // and words outside the box of this caption, are not the answer.
        let against = c.place != Place::Box
            && sheet.pairs.iter().any(|p| {
                p.value.iter().any(|w| c.value.contains(w))
                    || p.caption.iter().any(|w| c.site.words.contains(w))
            });
        c.features[24] = f32::from(u8::from(against && !c.value.is_empty()));
    }
    out
}

/// Numbers in front of captions: 1, 12a, (3).
fn items(sheet: &Sheet) -> Vec<usize> {
    let label = |w: usize| {
        let t = sheet.words[w]
            .text
            .trim_matches(|c: char| matches!(c, '(' | ')' | '.'));
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        (1..=2).contains(&digits)
            && t.len() <= digits + 1
            && t[digits..].chars().all(|c| c.is_ascii_alphabetic())
    };
    let wordy = |w: usize| {
        sheet.words[w]
            .text
            .chars()
            .filter(|c| c.is_alphabetic())
            .count()
            >= 3
    };
    let centre = |b: &Rect| b.x + b.w / 2.;
    // What stands to the right at the same height, also where a slanted scan
    // puts it on the next line.
    let beside = |segment: &super::sheet::Segment| {
        let b = &segment.bbox;
        let lines = segment.line.saturating_sub(1)..(segment.line + 2).min(sheet.lines.len());
        lines
            .flat_map(|l| sheet.lines[l].clone())
            .map(|s| &sheet.segments[s])
            .filter(|n| {
                n.bbox.x > b.x && (bottom(&n.bbox).min(bottom(b)) - n.bbox.y.max(b.y)) > 0.3 * b.h
            })
            .min_by(|x, y| x.bbox.x.total_cmp(&y.bbox.x))
            .filter(|n| n.words.clone().any(wordy))
            .map(|n| (n.bbox.x - right(b)) / segment.size.max(4.))
    };
    let mut out = Vec::new();
    // Every label that stands alone, with its centre, its number and its gap.
    let mut alone: Vec<(usize, f32, u32, f32)> = Vec::new();
    for segment in &sheet.segments {
        let first = segment.words.start;
        if !label(first) {
            continue;
        }
        if segment.words.len() > 1 {
            if wordy(first + 1) {
                out.push(first);
            }
        } else if let Some(gap) = beside(segment).filter(|g| *g < 6.) {
            let digits = sheet.words[first].text.chars().filter(char::is_ascii_digit);
            let number = digits.collect::<String>().parse().unwrap_or(0);
            alone.push((first, centre(&segment.bbox), number, gap));
        }
    }
    // Numbers further from their captions count when they stand in one column
    // and rise from one to the next.
    let size = |w: usize| sheet.words[w].size.max(4.);
    let mut columns: Vec<(f32, f32, f32)> = Vec::new();
    for &(first, at, _, gap) in &alone {
        let column: Vec<_> = alone
            .iter()
            .filter(|o| (o.1 - at).abs() <= size(first))
            .collect();
        let rising = column.windows(2).filter(|w| w[0].2 < w[1].2).count();
        let whole = column.len() >= 3 && rising * 4 >= (column.len() - 1) * 3;
        if whole {
            let y = |c: &(usize, f32, u32, f32)| sheet.words[c.0].bbox.y;
            columns.push((at, y(column[0]), y(column[column.len() - 1])));
        }
        if whole || gap < 2.5 {
            out.push(first);
        }
    }
    // A short word in such a column in front of a caption is a number read wrong.
    for segment in sheet.segments.iter().filter(|s| s.words.len() == 1) {
        let first = segment.words.start;
        let word = &sheet.words[first];
        let short = word.text.chars().count() <= 3
            && word.text.chars().any(char::is_alphanumeric)
            && value::ticked(&word.text).is_none();
        if short
            && !label(first)
            && columns.iter().any(|c| {
                (c.0 - centre(&word.bbox)).abs() <= size(first)
                    && (c.1..=c.2).contains(&word.bbox.y)
            })
            && beside(segment).is_some_and(|g| g < 6.)
        {
            out.push(first);
        }
    }
    out
}

/// One or two digits with a point, as printed in front of an item.
fn numbers_an_item(sheet: &Sheet, w: usize) -> bool {
    let word = &sheet.words[w];
    let digits = word.text.strip_suffix('.').unwrap_or("");
    let segment = &sheet.segments[word.segment];
    let followed = sheet.words.get(w + 1).is_some_and(|n| {
        n.segment == word.segment && n.text.starts_with(|c: char| c.is_alphabetic())
    });
    (1..=2).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && w == segment.words.start
        && (followed || segment.words.len() == 1)
}

/// A run that breaks off at a dash, a comma or an ampersand goes on: beside it when
/// a number is broken off, and else in the line below.
fn onward(sheet: &Sheet, mut run: Vec<usize>, taken: &[bool]) -> Vec<usize> {
    let Some((&first, &last)) = run.first().zip(run.last()) else {
        return run;
    };
    let (word, own) = (&sheet.words[last], sheet.words[last].segment);
    let segment = &sheet.segments[own];
    if last + 1 != segment.words.end {
        return run;
    }
    let free =
        |s: &super::sheet::Segment| !s.words.clone().any(|w| taken[w] || sheet.words[w].colon);
    // A wide gap inside a value: P.O.   Box 447, or Liquid   salt water.
    if let Some(next) = sheet.segments[..sheet.lines[segment.line].end].get(own + 1)
        && next.bbox.x - right(&segment.bbox) < 3. * segment.size
        && (word.text.ends_with(['.', ',']) && word.text.contains(char::is_alphabetic)
            || sheet.words[next.words.start]
                .text
                .starts_with(char::is_lowercase))
        && free(next)
    {
        run.extend(next.words.clone());
        return run;
    }
    if !word.text.ends_with(['-', '–', ',', '&']) {
        return run;
    }
    let number = |w: usize| {
        sheet.words[w]
            .text
            .starts_with(|c: char| c.is_ascii_digit())
    };
    if word.text.len() > 1 && word.text.ends_with(['-', '–']) && number(last) {
        let beside = &sheet.segments[own + 1..sheet.lines[segment.line].end.max(own + 1)];
        if let Some(next) = beside.first().filter(|n| free(n) && number(n.words.start)) {
            run.extend(next.words.clone());
        }
        return run;
    }
    let left = sheet.words[first].bbox.x;
    if run.len() > 1
        && let Some(line) = sheet.lines.get(segment.line + 1)
        && let Some(next) = line.clone().map(|s| &sheet.segments[s]).find(|s| {
            (s.bbox.x - left).abs() <= segment.size
                && s.bbox.y - bottom(&segment.bbox) < 0.9 * segment.size
                && (s.size - segment.size).abs() < 1.
        })
        && free(next)
    {
        run.extend(next.words.clone());
    }
    run
}

/// An address is printed over several lines, often under a caption that also
/// asks for a name, which then stands in the first line.
fn lines_below(sheet: &Sheet, site: &Site, first: Vec<usize>, taken: &[bool]) -> Vec<usize> {
    let Some(&start) = first.first() else {
        return first;
    };
    let own = &sheet.segments[sheet.words[start].segment];
    let (left, mut above, mut line) = (sheet.words[start].bbox.x, bottom(&own.bbox), own.line);
    let mut lines = vec![first];
    while lines.len() < 5 {
        line += 1;
        let Some(next) = sheet.lines.get(line) else {
            break;
        };
        let under = next
            .clone()
            .map(|s| &sheet.segments[s])
            .find(|s| (s.bbox.x - left).abs() <= own.size);
        let Some(under) = under else {
            // A line of another column may stand between two lines of the block.
            if next
                .clone()
                .any(|s| sheet.segments[s].bbox.y > above + own.size * 1.2)
            {
                break;
            }
            continue;
        };
        // A line that begins under the caption has a caption of its own.
        let edge = sheet.words[site.words[0]].bbox.x;
        let asks = |s: usize| {
            let b = &sheet.segments[s].bbox;
            (b.x - edge).abs() < own.size && right(b) < left
        };
        if edge < left - own.size && next.clone().any(asks) {
            break;
        }
        let words = under.words.clone();
        if under.bbox.y - above > own.size * 0.9
            || words.clone().any(|w| taken[w] || sheet.words[w].colon)
        {
            break;
        }
        above = bottom(&under.bbox);
        lines.push(words.collect());
    }
    let named = site.words.iter().any(|&w| {
        text::tokens(&sheet.words[w].text)
            .iter()
            .any(|t| t == "name")
    });
    lines
        .into_iter()
        .skip(usize::from(named))
        .flatten()
        .collect()
}

/// The runs of words a caption may point to.
/// Whether a printed word is a unit of measure.
fn units(word: &str) -> bool {
    const UNITS: &[&str] = &[
        "ft", "feet", "foot", "mile", "miles", "acre", "acres", "psi", "psig", "bbl", "bbls",
        "bpd", "mcf", "mcfd", "bwpd", "bopd", "%", "percent", "days", "hours", "hrs", "months",
        "years", "lbs", "gal", "sacks", "sx", "kg", "km", "inches", "sq",
    ];
    let word = word.trim_matches(['(', ')', '.', ',', ':']).to_lowercase();
    UNITS.contains(&word.as_str())
}

/// A sheet as a caption is read on it: the words that belong to other captions,
/// and how the document writes its numbers.
struct Paper<'a> {
    sheet: &'a Sheet,
    taken: &'a [bool],
    habits: &'a Habits,
}

/// The print at one place beside a caption, and its distance in sizes of the type.
struct Spot {
    place: Place,
    words: Vec<usize>,
    distance: f32,
}

fn regions(paper: &Paper<'_>, site: &Site, block: bool) -> Vec<Spot> {
    let Paper { sheet, taken, .. } = *paper;
    let mut out: Vec<Spot> = Vec::new();
    let last = *site.words.last().expect("a site holds words");
    let first = site.words[0];
    let segment = sheet.words[last].segment;
    let s = &sheet.segments[segment];
    let area = site.words.iter().fold(sheet.words[first].bbox, |a, &w| {
        union(a, &sheet.words[w].bbox)
    });
    let clear = |from: usize, to: usize| -> Vec<usize> {
        let mut run = Vec::new();
        for w in (from..to).take_while(|&w| !taken[w]) {
            let word = &sheet.words[w];
            if run.is_empty()
                && !word.text.chars().any(char::is_alphanumeric)
                && value::ticked(&word.text).is_none()
                && !word.text.contains(['$', '€', '£', '('])
            {
                // A minus that opens the print of an amount: - $ 500.00.
                let opens = sheet.segments[word.segment].words.start == w && w + 1 < to;
                let signed = opens
                    && matches!(word.text.as_str(), "-" | "−" | "–")
                    && sheet.words[w + 1]
                        .text
                        .starts_with(|c: char| c.is_ascii_digit() || matches!(c, '$' | '€' | '£'));
                if !signed {
                    continue;
                }
            }
            run.push(w);
        }
        run
    };
    let from = last + 1 + site.remark;
    let rest = clear(from, s.words.end);
    let blocked =
        (from..s.words.end).any(|w| sheet.words[w].text.chars().any(char::is_alphanumeric));
    if !rest.is_empty() {
        out.push(Spot {
            place: Place::Inline,
            words: onward(sheet, rest, taken),
            distance: 0.,
        });
    }
    // A remark after the caption belongs to it: Name (Last, First).
    if !blocked || site.runs_on {
        let line = &sheet.lines[s.line];
        if segment + 1 < line.end {
            let next = &sheet.segments[segment + 1];
            let gap = (next.bbox.x - right(&s.bbox)) / s.size.max(4.);
            let run = clear(next.words.start, next.words.end);
            out.push(Spot {
                place: Place::Right,
                words: if block {
                    lines_below(sheet, site, run, taken)
                } else {
                    onward(sheet, run, taken)
                },
                distance: gap,
            });
        }
        // Down to three lines below, the first run that shares the width.
        let mut l = s.line + 1;
        while let Some(line) = sheet.lines.get(l) {
            let under = line.clone().find(|&b| {
                let b = &sheet.segments[b].bbox;
                b.x < right(&area) && right(b) > area.x - s.size
            });
            if let Some(b) = under {
                let b = &sheet.segments[b];
                let drop = (b.bbox.y - bottom(&area)) / s.size.max(4.);
                if drop < 2.6 {
                    let mut run = clear(b.words.start, b.words.end);
                    // A run that starts far to the left belongs to another column.
                    if b.bbox.x < area.x - s.size * 3. {
                        run.retain(|&w| sheet.words[w].bbox.x >= area.x - s.size);
                    }
                    out.push(Spot {
                        place: Place::Below,
                        words: if block {
                            lines_below(sheet, site, run, taken)
                        } else {
                            onward(sheet, run, taken)
                        },
                        distance: drop.max(0.),
                    });
                }
                break;
            }
            l += 1;
            if l > s.line + 4 {
                break;
            }
        }
    }
    // A number stands in front of its unit: 1440 ft. from the North line.
    if first > 0 && units(&sheet.words[first].text) {
        let (number, unit) = (&sheet.words[first - 1], &sheet.words[first]);
        let line = |w: &super::sheet::Word| sheet.segments[w.segment].line;
        if line(number) == line(unit)
            && unit.bbox.x - right(&number.bbox) < 2.5 * unit.size
            && number.text.contains(|c: char| c.is_ascii_digit())
            && !taken[first - 1]
        {
            out.push(Spot {
                place: Place::Before,
                words: vec![first - 1],
                distance: 0.,
            });
        }
    }
    // A tick box or a cross stands in front of its label.
    // The word Yes in front of No is the label of the other box.
    if first > 0
        && value::ticked(&sheet.words[first - 1].text).is_some()
        && sheet.words[first - 1]
            .text
            .chars()
            .filter(|c| c.is_alphabetic())
            .count()
            <= 1
        && sheet.segments[sheet.words[first - 1].segment].line
            == sheet.segments[sheet.words[first].segment].line
    {
        out.push(Spot {
            place: Place::Before,
            words: vec![first - 1],
            distance: 0.,
        });
    }
    out
}

/// The other answer of a printed pair, on the same line and close by.
fn opposite(sheet: &Sheet, w: usize, said: bool) -> Option<usize> {
    let line = sheet.segments[sheet.words[w].segment].line;
    let words = |s: usize| sheet.segments[s].words.clone();
    let near = 8. * sheet.words[w].size.max(4.);
    sheet.lines[line].clone().flat_map(words).find(|&o| {
        let gap = (sheet.words[o].bbox.x - right(&sheet.words[w].bbox))
            .max(sheet.words[w].bbox.x - right(&sheet.words[o].bbox));
        o != w && gap < near && value::answer(&sheet.words[o].text) == Some(!said)
    })
}

/// The answer printed after a box, when the word is a bare box: the Yes of ☐ Yes.
fn named(sheet: &Sheet, w: usize) -> usize {
    let bare = !sheet.words[w].text.contains(char::is_alphabetic)
        || sheet.words[w].text.chars().count() == 1;
    let next = sheet.words.get(w + 1).filter(|n| {
        n.segment == sheet.words[w].segment || {
            let gap = n.bbox.x - right(&sheet.words[w].bbox);
            sheet.segments[n.segment].line == sheet.segments[sheet.words[w].segment].line
                && (0. ..2. * n.size.max(4.)).contains(&gap)
        }
    });
    match next {
        Some(n) if bare && value::answer(&n.text).is_some() => w + 1,
        _ => w,
    }
}

/// Whether a mark stands right before an answer.
fn marked(sheet: &Sheet, w: usize) -> bool {
    w > 0 && {
        let (mark, word) = (&sheet.words[w - 1], &sheet.words[w]);
        sheet.segments[mark.segment].line == sheet.segments[word.segment].line
            && word.bbox.x - right(&mark.bbox) < 3. * word.size.max(4.)
            && value::answer(&mark.text).is_none()
            && value::ticked(&mark.text) == Some(true)
    }
}

fn candidate(
    field: usize,
    wanted: &Wanted<'_>,
    paper: &Paper<'_>,
    site: &Site,
    spot: Spot,
) -> Option<Candidate> {
    let Paper {
        sheet,
        taken,
        habits,
    } = *paper;
    let Spot {
        place,
        words: region,
        distance,
    } = spot;
    let number = wanted.measured || wanted.sort.counts();
    if place == Place::Before && wanted.sort != Sort::Mark && !number {
        return None;
    }
    // A mark is no number, and a number is no mark.
    if place == Place::Before && number == value::ticked(&sheet.words[region[0]].text).is_some() {
        return None;
    }
    let words: Vec<&str> = region
        .iter()
        .map(|&w| sheet.words[w].text.as_str())
        .collect();
    let (chosen, fit): (Range<usize>, f32) = if region.is_empty() {
        (0..0, 0.)
    } else if let Kind::Choice(options) = &wanted.field.kind {
        let read = (1..=words.len().min(8))
            .filter_map(|n| value::option(options, &words[..n].join(" ")).map(|(_, s)| (n, s)));
        let best = read.fold(None, |b: Option<(usize, f32)>, x| {
            if b.is_none_or(|b| x.1 > b.1) {
                Some(x)
            } else {
                b
            }
        })?;
        (0..best.0, best.1)
    } else {
        value::find(wanted.sort, &words, &tied(sheet, &region), habits)?
    };
    let mut value: Vec<usize> = region[chosen].to_vec();
    // Yes and No printed side by side are the names of two boxes. The one with a
    // mark is the answer; without a mark there is none.
    if wanted.sort == Sort::Mark
        && let [w] = value[..]
        && let w = named(sheet, w)
        && let Some(said) = value::answer(&sheet.words[w].text)
        && let Some(other) = opposite(sheet, w, said)
    {
        value = vec![match (marked(sheet, w), marked(sheet, other)) {
            (true, false) => w,
            (false, true) => other,
            _ => return None,
        }];
    }
    let printed: String = value
        .iter()
        .map(|&w| sheet.words[w].text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if wanted.measured && !value.is_empty() && !value::measure(&printed) {
        return None;
    }
    // An address holds a number: that of the house, the box or the ZIP code.
    if wanted.block && !value.is_empty() && !printed.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    // Yes No, a question, and the end of a remark in brackets are printed for
    // whoever fills the form.
    if wanted.sort == Sort::Text && !value.is_empty() && asked(&printed) {
        return None;
    }
    let sample = if value.is_empty() || wanted.samples.is_empty() {
        0.
    } else {
        let mine = outline(&printed);
        f32::from(u8::from(wanted.samples.contains(&mine)))
    };
    // 17. alone, or in front of a word, numbers the next item of the form.
    if let [w] = value[..]
        && numbers_an_item(sheet, w)
    {
        return None;
    }
    let twin = !site.colon
        && place != Place::Below
        && !value.is_empty()
        && value
            .iter()
            .chain(&site.words)
            .all(|&w| sheet.words[w].bold);
    let crowded = value.iter().any(|&w| sheet.words[w].colon || taken[w]);
    let flag = |b: bool| f32::from(u8::from(b));
    let features = [
        1.,
        site.likeness,
        site.cover,
        site.clean,
        flag(site.quoted),
        flag(site.starts),
        flag(site.colon),
        flag(site.ends),
        flag(place == Place::Inline),
        flag(place == Place::Right),
        flag(place == Place::Below),
        flag(place == Place::Before),
        distance.min(30.) / 30.,
        fit,
        flag(crowded),
        (site.avoid - site.likeness).max(0.) + 0.5 * site.avoid,
        sample,
        (sheet.number.saturating_sub(1) as f32).min(20.) / 20.,
        flag(site.runs_on && place == Place::Inline),
        flag(twin),
        flag(site.section),
        0.,
        0.,
        0.,
        0.,
        site.near,
    ];
    Some(Candidate {
        field,
        site: site.clone(),
        value,
        place,
        features,
    })
}

/// Which words go on with the number of the word before them.
pub fn tied(sheet: &Sheet, words: &[usize]) -> Vec<bool> {
    let next = words
        .windows(2)
        .map(|w| w[1] == w[0] + 1 && sheet.words[w[1]].tied);
    std::iter::once(false).chain(next).collect()
}

/// Words of a caption that names another paper: Refer Inv No, Original invoice.
const REFERS: &[&str] = &[
    "refer",
    "refers",
    "ref",
    "reference",
    "original",
    "related",
    "against",
    "previous",
    "prior",
];

/// Whether the caption, or the words in front of it, speak of another paper.
fn refers(sheet: &Sheet, site: &Site) -> bool {
    let first = site.words[0];
    let from = sheet.segments[sheet.words[first].segment].words.start;
    let before = (from..first).rev().take_while(|&w| !sheet.words[w].colon);
    before.take(3).chain(site.words.iter().copied()).any(|w| {
        let words = text::tokens(&sheet.words[w].text);
        words.iter().any(|t| REFERS.contains(&t.as_str()))
    })
}

pub fn area(sheet: &Sheet, words: &[usize]) -> Option<Rect> {
    words
        .iter()
        .map(|&w| sheet.words[w].bbox)
        .reduce(|a, b| union(a, &b))
}
