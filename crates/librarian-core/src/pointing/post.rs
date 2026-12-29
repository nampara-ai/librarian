//! Postal addresses. An address has a form of its own: a town, a state, a code,
//! and a street above or before them. It is found without a caption and then
//! answers the fields that ask for one of its parts.
use super::{
    find::area,
    sheet::{Sheet, bottom, right},
    text,
};
use crate::layout::Rect;

/// Whether a word is the short name of a state of the United States: TX.
pub fn abbreviated(word: &str) -> bool {
    let low = word.to_lowercase();
    word.len() == 2 && word != low && STATES.iter().any(|s| s.0 == low)
}

const STATES: &[(&str, &str)] = &[
    ("al", "alabama"),
    ("ak", "alaska"),
    ("az", "arizona"),
    ("ar", "arkansas"),
    ("ca", "california"),
    ("co", "colorado"),
    ("ct", "connecticut"),
    ("de", "delaware"),
    ("dc", "dc"),
    ("fl", "florida"),
    ("ga", "georgia"),
    ("hi", "hawaii"),
    ("id", "idaho"),
    ("il", "illinois"),
    ("in", "indiana"),
    ("ia", "iowa"),
    ("ks", "kansas"),
    ("ky", "kentucky"),
    ("la", "louisiana"),
    ("me", "maine"),
    ("md", "maryland"),
    ("ma", "massachusetts"),
    ("mi", "michigan"),
    ("mn", "minnesota"),
    ("ms", "mississippi"),
    ("mo", "missouri"),
    ("mt", "montana"),
    ("ne", "nebraska"),
    ("nv", "nevada"),
    ("nh", "hampshire"),
    ("nj", "jersey"),
    ("nm", "mexico"),
    ("ny", "york"),
    ("nc", "carolina"),
    ("nd", "dakota"),
    ("oh", "ohio"),
    ("ok", "oklahoma"),
    ("or", "oregon"),
    ("pa", "pennsylvania"),
    ("pr", "puerto"),
    ("ri", "island"),
    ("sc", "carolina"),
    ("sd", "dakota"),
    ("tn", "tennessee"),
    ("tx", "texas"),
    ("ut", "utah"),
    ("vt", "vermont"),
    ("va", "virginia"),
    ("wa", "washington"),
    ("wv", "virginia"),
    ("wi", "wisconsin"),
    ("wy", "wyoming"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Street,
    /// The second line of the street, such as a suite.
    Second,
    City,
    State,
    Code,
    Whole,
}

pub struct Post {
    pub name: Vec<usize>,
    pub street: Vec<Vec<usize>>,
    pub city: Vec<usize>,
    pub state: Vec<usize>,
    pub code: Vec<usize>,
    pub bbox: Rect,
}

/// What part of an address a field asks for, and the words that say whose.
pub fn asks(name: &str, around: &[&str]) -> Option<(Part, Vec<String>)> {
    let split = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let own = split(name);
    let has = |any: &[&str]| own.iter().any(|w| any.contains(&w.as_str()));
    let last = own.last()?.as_str();
    if has(&[
        "nearest",
        "distance",
        "direction",
        "from",
        "email",
        "web",
        "ip",
        "id",
        "type",
        "tax",
        "wages",
        "count",
    ]) {
        return None;
    }
    let part = if has(&["zip", "zipcode", "postal", "postcode"]) {
        Part::Code
    } else if matches!(last, "city" | "town") {
        Part::City
    } else if last == "state" {
        Part::State
    } else if has(&["address", "street"]) && (last == "2" || last == "two") {
        Part::Second
    } else if has(&["street"]) || (has(&["address"]) && (last == "1" || last == "one")) {
        Part::Street
    } else if last == "address" {
        Part::Whole
    } else {
        return None;
    };
    const FORM: &[&str] = &[
        "address", "city", "town", "state", "zip", "zipcode", "postal", "postcode", "code",
        "street", "line", "one", "two", "1", "2", "or", "box", "po", "full", "mailing", "number",
        "location",
    ];
    let whose = around
        .iter()
        .flat_map(|a| split(a))
        .chain(own)
        .filter(|w| !FORM.contains(&w.as_str()))
        .collect();
    Some((part, whose))
}

fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric())
}

fn code(word: &str) -> bool {
    let (zip, more) = bare(word).split_once('-').unwrap_or((bare(word), "0000"));
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    digits(zip, 5) && digits(more, 4)
}

/// The words of a state name that end at a word, by its first one.
fn state(sheet: &Sheet, w: usize, from: usize) -> Option<usize> {
    let word = bare(&sheet.words[w].text);
    let low = word.to_lowercase();
    if word.len() == 2 && STATES.iter().any(|s| s.0 == low) && word != low {
        return Some(w);
    }
    let long = low.len() > 3 && STATES.iter().any(|s| s.1 == low);
    if !long || !word.starts_with(char::is_uppercase) && !word.starts_with(char::is_numeric) {
        return None;
    }
    let two = matches!(
        low.as_str(),
        "hampshire" | "jersey" | "mexico" | "york" | "carolina" | "dakota" | "island"
    );
    if !two {
        return Some(w);
    }
    let before = (w > from).then(|| bare(&sheet.words[w - 1].text).to_lowercase())?;
    ["new", "north", "south", "rhode"]
        .contains(&before.as_str())
        .then_some(w - 1)
}

/// The addresses of a page.
pub fn posts(sheet: &Sheet) -> Vec<Post> {
    let mut out = Vec::new();
    for (l, line) in sheet.lines.iter().enumerate() {
        let Some(from) = line.clone().next().map(|s| sheet.segments[s].words.start) else {
            continue;
        };
        let end = sheet.segments[line.end - 1].words.end;
        let mut last = from;
        for w in from..end {
            let Some(first) = state(sheet, w, from).filter(|&f| f > last) else {
                continue;
            };
            let size = sheet.words[w].size.max(4.);
            let next = (w + 1 < end && code(&sheet.words[w + 1].text))
                .then_some(w + 1)
                .filter(|&n| sheet.words[n].bbox.x - right(&sheet.words[w].bbox) < 12. * size);
            // Without a code only the comma tells a town from any other word.
            if next.is_none() && !sheet.words[first - 1].text.ends_with(',') {
                continue;
            }
            if sheet.words[first].bbox.x - right(&sheet.words[first - 1].bbox) > 25. * size {
                continue;
            }
            // The town: words back to a comma, a figure or the start of the run.
            // Print with wide spaces keeps the words of a town apart.
            let mut run = first - 1;
            while run > last.max(from)
                && sheet.words[run].bbox.x - right(&sheet.words[run - 1].bbox) < 2.2 * size
                && !sheet.words[run - 1].colon
            {
                run -= 1;
            }
            let mut city = Vec::new();
            for c in (run..first).rev() {
                let word = &sheet.words[c].text;
                if city.is_empty() && matches!(word.as_str(), "," | "." | "-") {
                    continue;
                }
                let stop = !word.starts_with(char::is_alphabetic)
                    || word.chars().any(|c| c.is_ascii_digit())
                    || word.ends_with(':')
                    || (word.ends_with([',', '.', ';'])
                        && !city.is_empty()
                        && bare(word).len() > 2);
                if stop || city.len() == 4 {
                    break;
                }
                city.insert(0, c);
            }
            let Some(&town) = city.first() else { continue };
            let post = above(sheet, l, run, town, city, (first..=w).collect(), next);
            last = next.unwrap_or(w) + 1;
            out.push(post);
        }
    }
    out
}

/// Complete an address with its street, before the town or in the lines above.
fn above(
    sheet: &Sheet,
    line: usize,
    run: usize,
    town: usize,
    city: Vec<usize>,
    state: Vec<usize>,
    code: Option<usize>,
) -> Post {
    let road = |words: &[usize]| {
        words.iter().any(|&w| {
            let t = &sheet.words[w].text;
            t.chars().any(|c| c.is_ascii_digit()) || bare(t).eq_ignore_ascii_case("box")
        })
    };
    let mut street: Vec<Vec<usize>> = Vec::new();
    let mut name = Vec::new();
    // Dashes may part the street from the town.
    let mut before: Vec<usize> = (run..town).collect();
    while before
        .last()
        .is_some_and(|&w| bare(&sheet.words[w].text).is_empty())
    {
        before.pop();
    }
    if road(&before) {
        street.push(before);
    } else {
        let left = sheet.words[town].bbox.x;
        let last = code.or(state.last().copied()).unwrap_or(town);
        let middle = (left + right(&sheet.words[last].bbox)) / 2.;
        let size = sheet.words[town].size.max(4.);
        let mut top = sheet.words[town].bbox.y;
        for l in (line.saturating_sub(6)..line).rev() {
            let own = sheet.lines[l]
                .clone()
                .map(|s| &sheet.segments[s])
                .find(|s| {
                    let centre = s.bbox.x + s.bbox.w / 2.;
                    (s.bbox.x - left).abs() < 2. * size || (centre - middle).abs() < 1.5 * size
                });
            let Some(own) = own else {
                continue;
            };
            let words: Vec<usize> = own.words.clone().collect();
            let asks = words.iter().any(|&w| sheet.words[w].colon);
            if top - bottom(&own.bbox) > 1.6 * size || asks {
                break;
            }
            top = own.bbox.y;
            if road(&words) && street.len() < 2 {
                street.insert(0, words);
            } else {
                name = words;
                break;
            }
        }
        // The line over a street without a figure of its own is no street.
        if street.is_empty() {
            name.clear();
        }
    }
    let words: Vec<usize> = street
        .iter()
        .flatten()
        .chain(&city)
        .chain(&state)
        .copied()
        .chain(code)
        .collect();
    Post {
        bbox: area(sheet, &words).unwrap_or_default(),
        name,
        street,
        city,
        state,
        code: code.into_iter().collect(),
    }
}

impl Post {
    /// The words of one part, by lines.
    pub fn part(&self, part: Part) -> Vec<Vec<usize>> {
        let some = |w: &Vec<usize>| {
            if w.is_empty() {
                vec![]
            } else {
                vec![w.clone()]
            }
        };
        match part {
            Part::Street => self.street.first().map(some).unwrap_or_default(),
            Part::Second => self.street.get(1).map(some).unwrap_or_default(),
            Part::City => some(&self.city),
            Part::State => some(&self.state),
            Part::Code => some(&self.code),
            Part::Whole => {
                let mut lines = self.street.clone();
                if lines.is_empty() {
                    return vec![];
                }
                lines.push([&self.city[..], &self.state, &self.code].concat());
                lines
            }
        }
    }

    /// How clearly the print around the address says whose it is: 0 to 1.
    pub fn near(&self, sheet: &Sheet, whose: &[String]) -> f32 {
        let size = sheet.words[self.city[0]].size.max(4.);
        let own =
            |w: usize| self.city.contains(&w) || self.street.iter().flatten().any(|&s| s == w);
        let top = self
            .name
            .first()
            .map_or(self.bbox.y, |&w| sheet.words[w].bbox.y);
        let mut sum = 0.;
        for role in whose {
            let mut best = 0f32;
            for (w, word) in sheet.words.iter().enumerate() {
                let b = &word.bbox;
                let up = top - bottom(b);
                let over = up > -0.5 * size
                    && up < 6. * size
                    && b.x < right(&self.bbox) + 2. * size
                    && right(b) > self.bbox.x - 6. * size;
                let beside = b.y + b.h > top - 0.5 * size
                    && b.y < bottom(&self.bbox)
                    && right(b) < self.bbox.x
                    && self.bbox.x - right(b) < 20. * size;
                if (over || beside) && !own(w) {
                    let like = text::tokens(&word.text)
                        .iter()
                        .map(|t| text::alike(t, role))
                        .fold(0., f32::max);
                    let far = if over { up.max(0.) / (12. * size) } else { 0.2 };
                    if like >= 0.85 {
                        best = best.max(like - far);
                    }
                }
            }
            sum += best;
        }
        sum / whose.len().max(1) as f32
    }
}
