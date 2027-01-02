#![forbid(unsafe_code)]
//! Source-grouped selection over already decoded OCR evidence.

mod index;
mod policy;
pub use index::Language;
use index::invalid;
use serde::{Deserialize, Deserializer, Serialize, de};
use smallvec::SmallVec;
use std::{borrow::Cow, collections::HashMap, fmt, io::Result, marker::PhantomData};

pub type Reading = (String, f64);

#[derive(Deserialize)]
pub struct Row {
    pub id: String,
    pub source: String,
    #[serde(rename = "box")]
    pub bounds: [i32; 4],
    pub chosen: Option<usize>,
    pub views: Vec<Reading>,
}

#[derive(Deserialize)]
pub struct Observation {
    pub beam: Vec<Reading>,
    pub contrast: Reading,
    pub greedy: Reading,
}

fn unique<'de, D, T>(d: D) -> std::result::Result<HashMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Map<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> de::Visitor<'de> for Map<T> {
        type Value = HashMap<String, T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map with unique crop IDs")
        }
        fn visit_map<A: de::MapAccess<'de>>(
            self,
            mut m: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut map = HashMap::new();
            while let Some((id, value)) = m.next_entry()? {
                if map.insert(id, value).is_some() {
                    return Err(de::Error::custom("Duplicate crop ID"));
                }
            }
            Ok(map)
        }
    }
    d.deserialize_map(Map(PhantomData))
}

#[derive(Deserialize)]
pub struct Batch {
    pub rows: Vec<Row>,
    #[serde(deserialize_with = "unique")]
    pub evidence: HashMap<String, Observation>,
    #[serde(default, deserialize_with = "unique")]
    pub recrops: HashMap<String, Vec<Reading>>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Decision<'a> {
    pub original: &'a str,
    pub prior: &'a str,
    pub selected: &'a str,
    pub rank: Option<usize>,
    pub reasons: Vec<&'static str>,
}

pub type Decisions<'a> = HashMap<&'a str, Decision<'a>>;

struct Word<'a> {
    row: &'a Row,
    data: &'a Observation,
    extra: &'a [Reading],
    original: &'a str,
    old: Cow<'a, str>,
    support: usize,
    locked: f64,
    neighbor_votes: usize,
    prior: &'a str,
}

fn trim(s: &str) -> &str {
    s.trim_matches([',', '.', ':', '-'])
}

impl<'a> Word<'a> {
    fn prepare(
        row: &'a Row,
        data: &'a Observation,
        extra: &'a [Reading],
        lang: &Language,
    ) -> Result<Self> {
        if data.beam.len() > 5
            || row
                .views
                .iter()
                .chain(&data.beam)
                .chain([&data.greedy, &data.contrast])
                .chain(extra)
                .any(|(_, p)| !(0.0..=1.0).contains(p))
        {
            return Err(invalid("Invalid optical evidence"));
        }
        let original = match row.chosen {
            Some(i) => row
                .views
                .get(i)
                .ok_or_else(|| invalid("Invalid view index"))?
                .0
                .as_str(),
            None => "",
        };
        let old = lang.key(original);
        let term = trim(&old);
        let mut support = 0;
        let mut neighbor_votes = 0;
        let mut locked = 0.0_f64;
        for (text, p) in &row.views {
            if text == original {
                locked = locked.max(*p);
                support += usize::from(!old.is_empty());
                neighbor_votes += 1;
                continue;
            }
            if text.is_empty() {
                continue;
            }
            let (same, neighbor) = if text.as_bytes().iter().all(|&b| b > 32 && b < 128) {
                (
                    old.eq_ignore_ascii_case(text),
                    term.eq_ignore_ascii_case(trim(text)),
                )
            } else {
                let k = lang.key(text);
                (old == k, trim(&k) == term)
            };
            if same {
                locked = locked.max(*p);
                support += usize::from(!old.is_empty());
            }
            neighbor_votes += usize::from(neighbor);
        }
        if !lang.alpha(term) {
            neighbor_votes = 0
        }
        let (first, p) = data.beam.first().unwrap_or(&data.greedy);
        let prior = if *p >= 0.78
            && support <= 1
            && first.chars().any(|c| !index::space(c))
            && lang.key(first) != old
        {
            first.as_str()
        } else {
            original
        };
        Ok(Self {
            row,
            data,
            extra,
            original,
            old,
            support,
            locked,
            neighbor_votes,
            prior,
        })
    }

    fn neighbors<'b>(
        &'b self,
        group: &'b [Self],
        threshold: usize,
    ) -> impl Iterator<Item = &'b str> {
        group
            .iter()
            .filter(move |other| {
                other.neighbor_votes >= threshold
                    && policy::distinct(self.row.bounds, other.row.bounds)
            })
            .map(|other| trim(&other.old))
    }
}

/// Consumes no reference labels. Every pass rebuilds groups and evaluates the original views.
pub fn select<'a>(batch: &'a Batch, lang: &Language) -> Result<Decisions<'a>> {
    let n = batch.rows.len();
    if n == 0
        || batch.evidence.len() != n
        || batch
            .recrops
            .keys()
            .any(|k| !batch.evidence.contains_key(k))
    {
        return Err(invalid("Incorrect evidence membership"));
    }
    let mut groups: HashMap<&str, SmallVec<[usize; 5]>> = HashMap::with_capacity(n / 4);
    for (i, row) in batch.rows.iter().enumerate() {
        groups.entry(&row.source).or_default().push(i);
    }
    let mut out = HashMap::with_capacity(n);
    let mut words = Vec::with_capacity(5);
    for indices in groups.values() {
        words.clear();
        for &i in indices {
            let row = &batch.rows[i];
            let obs = batch
                .evidence
                .get(&row.id)
                .ok_or_else(|| invalid("Missing evidence"))?;
            let extra = batch.recrops.get(&row.id).map_or(&[][..], Vec::as_slice);
            words.push(Word::prepare(row, obs, extra, lang)?);
        }
        let links = policy::joins(&words, lang)?;
        for (word, link) in words.iter().zip(links) {
            let d = policy::decide(word, &words, link, lang)?;
            if out.insert(word.row.id.as_str(), d).is_some() {
                return Err(invalid("Duplicate record"));
            }
        }
    }
    Ok(out)
}
