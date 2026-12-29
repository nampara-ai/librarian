//! A font whose text layer is wrong, read like a cipher. Three witnesses speak
//! for each glyph: its shape, the letters beside it, and its place in the font,
//! because most programs number the glyphs in the order of the characters.
use super::letters::{LANGUAGES, Language};
use super::shape::NET;
use super::twins::alike;
use std::collections::{BTreeMap, HashMap};

const CHOICES: usize = 14;
const FAINT: f32 = -9.5;
const SHAPE: f32 = 3.0;
const CONTEXT: f32 = 0.15;
/// More uses than this add no weight to the letters beside a glyph.
const USES: f32 = 8.0;
const REPEAT: f32 = 2.5;
const BREAK: f32 = 9.0;
const ORDERED: f32 = 0.75;
const ROUNDS: usize = 5;
const TONGUES: usize = 3;

pub struct Sign {
    /// From the reader of shapes.
    pub likely: Vec<f32>,
    /// The character, where it is not in question.
    pub known: Option<char>,
}

pub struct Reading {
    /// The character of each sign and how sure it is, from 0 to 1.
    pub signs: Vec<(char, f32)>,
    /// How sure it is that a sign is this character or one that looks like it.
    pub alike: Vec<f32>,
    /// Bits for each character of the text.
    pub cost: f32,
}

type Choices = Vec<(char, f32)>;

fn cheapest(choices: &Choices) -> char {
    let least = choices.iter().min_by(|a, b| a.1.total_cmp(&b.1));
    least.map_or('\u{fffd}', |(c, _)| *c)
}

fn plain(c: char) -> bool {
    c.is_ascii_graphic()
}

/// The cheapest characters. Where the font is in order, ASCII characters
/// ascend, and a character out of its place has a price.
fn settle(choices: &[Choices], in_order: bool) -> Vec<char> {
    if !in_order {
        return choices.iter().map(cheapest).collect();
    }
    // The last character in order, with the cost so far and where it came from.
    type Front = HashMap<u32, (f32, u32, char)>;
    let mut fronts: Vec<Front> = vec![HashMap::from([(0, (0.0, 0, ' '))])];
    for signs in choices {
        let before = &fronts[fronts.len() - 1];
        let mut low: Vec<(u32, f32)> = before.iter().map(|(k, v)| (*k, v.0)).collect();
        low.sort_by_key(|(k, _)| *k);
        let least = low.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1));
        let mut after = Front::new();
        let mut offer = |to: u32, cost: f32, from: u32, c: char| {
            let slot = after.entry(to).or_insert((f32::MAX, from, c));
            if cost < slot.0 {
                *slot = (cost, from, c);
            }
        };
        for &(c, cost) in signs {
            let code = u32::from(c);
            let toll = if plain(c) { BREAK } else { 0.0 };
            for &(k, v) in &low {
                offer(k, v + cost + toll, k, c);
            }
            if plain(c) {
                let behind = low.iter().filter(|(k, _)| *k < code);
                if let Some(&(k, v)) = behind.min_by(|a, b| a.1.total_cmp(&b.1)) {
                    offer(code, v + cost, k, c);
                }
                if let Some((k, v)) = least {
                    offer(code, v + cost + BREAK, k, c);
                }
            }
        }
        fronts.push(after);
    }
    let last = &fronts[fronts.len() - 1];
    let end = last.iter().min_by(|a, b| a.1.0.total_cmp(&b.1.0));
    let mut at = end.map_or(0, |(k, _)| *k);
    let mut read = Vec::with_capacity(choices.len());
    for front in fronts[1..].iter().rev() {
        let (_, from, c) = front[&at];
        read.push(c);
        at = from;
    }
    read.reverse();
    read
}

/// `words` holds the words of the text as indices into `signs`, with their number.
pub fn decode(signs: &[Sign], words: &[(Vec<usize>, u32)]) -> Option<Reading> {
    let classes = &NET.classes;
    let shapes: Vec<Choices> = signs
        .iter()
        .map(|sign| {
            if let Some(c) = sign.known {
                return vec![(c, 0.0)];
            }
            let mut ranked: Vec<usize> = (0..classes.len()).collect();
            ranked.sort_by(|a, b| sign.likely[*b].total_cmp(&sign.likely[*a]));
            let kept = ranked.iter().take(CHOICES).enumerate();
            kept.filter(|(rank, class)| *rank == 0 || sign.likely[**class] > FAINT)
                .map(|(_, class)| (classes[*class], -SHAPE * sign.likely[*class]))
                .collect()
        })
        .collect();
    let lead: Vec<char> = shapes.iter().map(cheapest).filter(|c| plain(*c)).collect();
    let rising = lead.windows(2).filter(|pair| pair[0] <= pair[1]).count();
    let in_order = lead.len() >= 6 && rising as f32 > ORDERED * (lead.len() - 1) as f32;

    // How often a sign follows another. The edge of a word is one more sign.
    let edge = signs.len();
    let mut pairs: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    let mut uses = vec![0_u32; signs.len()];
    for (word, count) in words {
        let mut before = edge;
        for &sign in word {
            uses[sign] += count;
            *pairs.entry((before, sign)).or_default() += count;
            before = sign;
        }
        *pairs.entry((before, edge)).or_default() += count;
    }
    let total: u32 = pairs.values().sum();
    let mut beside: Vec<Vec<(usize, usize, f32)>> = vec![Vec::new(); signs.len() + 1];
    for (&(a, b), &count) in &pairs {
        beside[a].push((a, b, count as f32));
        if a != b {
            beside[b].push((a, b, count as f32));
        }
    }
    let expense = |language: &Language, text: &[char]| {
        let costs = pairs.iter();
        let costs = costs.map(|(&(a, b), &count)| language.cost(text[a], text[b]) * count as f32);
        costs.sum::<f32>() / total.max(1) as f32
    };
    let weigh = |language: &Language, text: &mut Vec<char>, sign: usize| -> Choices {
        let weight = CONTEXT * (USES / uses[sign].max(1) as f32).min(1.0);
        let kept = text[sign];
        let choices = shapes[sign].iter().map(|&(c, shape)| {
            text[sign] = c;
            let costs = beside[sign].iter();
            let costs = costs.map(|&(a, b, count)| language.cost(text[a], text[b]) * count);
            (c, shape + weight * costs.sum::<f32>())
        });
        let mut choices: Choices = choices.collect();
        text[sign] = kept;
        if !in_order {
            for (c, cost) in &mut choices {
                let twins = text.iter().filter(|other| *other == c).count();
                *cost += REPEAT * (twins - usize::from(*c == kept)) as f32;
            }
        }
        choices
    };
    let settle = |choices: &[Choices]| {
        let mut text = settle(choices, in_order);
        text.push(' ');
        text
    };
    let first = settle(&shapes);
    let mut tongues: Vec<(f32, &Language)> = LANGUAGES
        .iter()
        .map(|language| (expense(language, &first), language))
        .collect();
    tongues.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f32, Vec<char>, &Language)> = None;
    for (_, language) in tongues.into_iter().take(TONGUES) {
        let mut text = first.clone();
        for _ in 0..ROUNDS {
            let choices: Vec<Choices> = (0..signs.len())
                .map(|sign| weigh(language, &mut text, sign))
                .collect();
            let next = settle(&choices);
            if next == text {
                break;
            }
            text = next;
        }
        let cost = expense(language, &text);
        if best.as_ref().is_none_or(|(least, ..)| cost < *least) {
            best = Some((cost, text, language));
        }
    }
    let (cost, mut text, language) = best?;
    let mut certain = Vec::with_capacity(signs.len());
    let mut similar = Vec::with_capacity(signs.len());
    for sign in 0..signs.len() {
        let choices = weigh(language, &mut text, sign);
        let read = text[sign];
        let own = choices.iter().find(|(c, _)| *c == read)?.1;
        let share = |(c, cost): &(char, f32)| (*c, (own - cost).min(30.0).exp());
        let shares: Vec<(char, f32)> = choices.iter().map(share).collect();
        let sum: f32 = shares.iter().map(|(_, share)| share).sum();
        let family = shares.iter().filter(|(c, _)| *c == read || alike(*c, read));
        certain.push((read, 1.0 / sum));
        similar.push(family.map(|(_, share)| share).sum::<f32>() / sum);
    }
    Some(Reading {
        signs: certain,
        alike: similar,
        cost,
    })
}
