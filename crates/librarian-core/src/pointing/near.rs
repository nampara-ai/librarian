//! Nearness of meaning between a key and a printed caption that share no word.
//! A small table of word vectors; a phrase is the mean of its words.
const TABLE: &[u8] = include_bytes!("../../data/near16.bin");
const SIZE: usize = 16;

pub type Meaning = [f32; SIZE];

fn number(at: usize) -> usize {
    u32::from_le_bytes(TABLE[at..at + 4].try_into().expect("four bytes")) as usize
}

/// The row of a token, found by halving: the names are sorted.
fn row(token: &[u8]) -> Option<usize> {
    let count = number(4);
    let names = 8 + 4 * (count + 1);
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = (low + high) / 2;
        let name = &TABLE[names + number(8 + 4 * middle)..names + number(12 + 4 * middle)];
        match name.cmp(token) {
            std::cmp::Ordering::Equal => return Some(middle),
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
        }
    }
    None
}

fn add(sum: &mut Meaning, row: usize) {
    let count = number(4);
    let scales = 8 + 4 * (count + 1) + number(8 + 4 * count);
    let scale = f32::from_le_bytes(
        TABLE[scales + 4 * row..scales + 4 * row + 4]
            .try_into()
            .expect("four bytes"),
    );
    let at = scales + 4 * count + SIZE * row;
    for (s, &b) in sum.iter_mut().zip(&TABLE[at..at + SIZE]) {
        *s += scale * f32::from(b as i8);
    }
}

/// The parts of a word that the table knows, longest first.
fn pieces(word: &str, sum: &mut Meaning) {
    let mut rows = Vec::new();
    let mut from = 0;
    while from < word.len() {
        let mut to = word.len();
        let found = loop {
            if to == from {
                return;
            }
            if word.is_char_boundary(to) {
                let part = &word[from..to];
                let found = if from == 0 {
                    row(part.as_bytes())
                } else {
                    row(format!("##{part}").as_bytes())
                };
                if let Some(r) = found {
                    break r;
                }
            }
            to -= 1;
        };
        rows.push(found);
        from = to;
    }
    rows.into_iter().for_each(|r| add(sum, r));
}

/// The direction of a phrase, or none when the table knows no word of it.
pub fn meaning(text: &str) -> Option<Meaning> {
    let mut sum = [0.; SIZE];
    let mut before = ' ';
    let mut plain = String::with_capacity(text.len() + 4);
    for c in text.chars() {
        let c = if c == '_' { ' ' } else { c };
        // Keys join words by a capital letter: dueDate.
        if c.is_uppercase() && before.is_lowercase() {
            plain.push(' ');
        }
        before = c;
        plain.extend(c.to_lowercase());
    }
    for word in plain
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && w.len() <= 40)
    {
        pieces(word, &mut sum);
    }
    let length = sum.iter().map(|x| x * x).sum::<f32>().sqrt();
    (length > 1e-6).then(|| sum.map(|x| x / length))
}

pub fn near(a: &Meaning, b: &Meaning) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
