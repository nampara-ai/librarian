//! Subtotal, tax and total say each other's truth: of all the amounts that are
//! printed beside their captions, one choice often adds up and no other does.
//! This only ranks what is printed. No amount is computed.
use super::{
    find::{Candidate, Lens},
    habits::Habits,
    sheet::Sheet,
    text, value,
};

/// How many of the best amounts of each field are tried.
const TRIED: usize = 10;

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Net,
    Tax,
    Gross,
}

/// Whether a field asks for the total of the whole paper.
pub fn total(name: &str) -> bool {
    part(name) == Some(Part::Gross)
}

pub fn tax(name: &str) -> bool {
    part(name) == Some(Part::Tax)
}

fn part(name: &str) -> Option<Part> {
    let words = text::tokens(name);
    let has = |w: &str| words.iter().any(|t| t == w);
    let only = |all: &[&str]| words.iter().all(|t| all.contains(&t.as_str()));
    if has("subtotal")
        || has("sub") && has("total")
        || has("net") && only(&["net", "total", "amount"])
    {
        Some(Part::Net)
    } else if has("tax") && only(&["tax", "total", "amount", "sales"]) {
        Some(Part::Tax)
    } else if has("total") && only(&["total", "amount", "invoice", "grand", "gross", "due"]) {
        Some(Part::Gross)
    } else {
        None
    }
}

/// The amounts of a field that may be right: the candidate, its cents, its score.
type Amounts = Vec<(usize, i64, f32)>;

/// Raise the one choice of subtotal, tax and total that adds up.
pub fn settle(
    lens: &Lens<'_>,
    candidates: &[Candidate],
    scores: &mut [f32],
    sheets: &[Sheet],
    habits: &Habits,
) {
    let of = |wanted: Part| -> Option<Amounts> {
        let mut fields = (0..lens.wanted.len()).filter(|&f| {
            lens.wanted[f].sort == value::Sort::Money
                && part(&lens.wanted[f].field.name) == Some(wanted)
        });
        // Two totals in one record are totals of different things.
        let (field, None) = (fields.next()?, fields.next()) else {
            return None;
        };
        let mut all: Amounts = candidates
            .iter()
            .enumerate()
            .filter(|(i, c)| c.field == field && !c.value.is_empty() && scores[*i] > 0.02)
            .filter_map(|(i, c)| {
                let words = &sheets[c.site.sheet].words;
                let print: Vec<&str> = c.value.iter().map(|&w| words[w].text.as_str()).collect();
                let much = value::amount(&print.join(" "), habits.comma)?;
                Some((i, (much.abs() * 100.).round() as i64, scores[i]))
            })
            .collect();
        all.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
        all.truncate(TRIED);
        Some(all)
    };
    let (Some(net), Some(tax), Some(gross)) = (of(Part::Net), of(Part::Tax), of(Part::Gross))
    else {
        return;
    };
    let mut fits: Vec<[(usize, i64, f32); 3]> = Vec::new();
    for &n in &net {
        for &t in &tax {
            for &g in &gross {
                let own = |x: usize, y: usize| {
                    let (x, y) = (&candidates[x], &candidates[y]);
                    x.site.sheet != y.site.sheet || x.value != y.value
                };
                // One and two make three in every list of quantities.
                let plain = g.1 % 100 == 0 && g.1 < 10_000;
                let near = candidates[n.0].site.sheet == candidates[t.0].site.sheet
                    && candidates[t.0].site.sheet == candidates[g.0].site.sheet;
                if t.1 != 0
                    && t.1 < n.1
                    && n.1 + t.1 == g.1
                    && !plain
                    && near
                    && own(n.0, t.0)
                    && own(t.0, g.0)
                    && own(n.0, g.0)
                {
                    fits.push([n, t, g]);
                }
            }
        }
    }
    let amounts = |f: &[(usize, i64, f32); 3]| (f[0].1, f[1].1);
    let Some(first) = fits.first().map(amounts) else {
        return;
    };
    if fits.iter().any(|f| amounts(f) != first) {
        return;
    }
    for (role, others) in [&net, &tax, &gross].into_iter().enumerate() {
        let right = fits[0][role].1;
        for &(i, much, score) in others {
            scores[i] = if much == right {
                score.max(0.95)
            } else {
                score.min(0.5)
            };
        }
    }
}
