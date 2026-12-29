use super::{
    OcrWord,
    paddle::Reading,
    strip::{self, HEIGHT, Mask, Strip},
};
use librarian_core::layout::Doubt;

struct Group {
    text: String,
    from: f32,
    to: f32,
    score: f32,
    reread: bool,
    doubts: Vec<Doubt>,
}

pub fn words(strip: &Strip, reading: &Reading, letters: &[String], line: u32) -> Vec<OcrWord> {
    let mask = Mask::of(&strip.image);
    let blanks = mask.blanks();
    let width = strip.image.width();
    let mut groups: Vec<Group> = Vec::new();
    let mut apart = true;
    let digit = |at: Option<usize>| {
        let letter = at.and_then(|at| letters.get(at)).map(String::as_str);
        letter.is_some_and(|text| text.bytes().all(|b| b.is_ascii_digit()))
    };
    for (at, (run, letter)) in reading.runs.iter().zip(letters).enumerate() {
        let dashed = letter == "一" && digit(at.checked_sub(1)) && digit(Some(at + 1));
        let letter = if dashed { "-" } else { letter.as_str() };
        if letter.trim().is_empty() {
            apart = true;
            continue;
        }
        let centre = (run.start + run.end) as f32 / 2.0 * reading.stride;
        let others = reading.others.get(&run.start).filter(|_| !run.reread);
        let doubts = |text: &str| -> Vec<Doubt> {
            let at = text.chars().count() as u32;
            let read = letter.chars().next().unwrap_or_default();
            let others = others.into_iter().flatten();
            let doubts = others.map(|&(other, lead)| Doubt {
                at,
                read,
                other,
                lead,
            });
            doubts.collect()
        };
        match groups.last_mut().filter(|_| !apart) {
            Some(group) => {
                group.doubts.extend(doubts(&group.text));
                group.text.push_str(letter);
                group.to = centre;
                group.score = group.score.min(run.score);
                group.reread |= run.reread;
            }
            None => groups.push(Group {
                text: letter.to_owned(),
                from: centre,
                to: centre,
                score: run.score,
                reread: run.reread,
                doubts: doubts(""),
            }),
        }
        apart = false;
    }
    let mut cuts = vec![0];
    for pair in groups.windows(2) {
        let (from, to) = (pair[0].to, pair[1].from);
        let cut = blanks
            .iter()
            .map(|&(a, b)| ((a as f32).max(from), (b as f32).min(to)))
            .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
            .filter(|(a, b)| a < b)
            .unwrap_or((from, to));
        cuts.push(((cut.0 + cut.1) / 2.0).clamp(0.0, width as f32) as u32);
    }
    cuts.push(width);
    groups
        .into_iter()
        .zip(cuts.windows(2))
        .map(|(group, cut)| {
            let bounds = mask.bounds(cut[0], cut[1]);
            let (left, right) = bounds.map_or((cut[0], cut[1]), |b| (b[0], b[2]));
            OcrWord {
                text: group.text,
                rect: strip::place(&strip.quad, width, [left, 0, right.max(left + 1), HEIGHT]),
                line,
                score: group.score.clamp(0.0, 1.0),
                ink: bounds.map(|b| strip::place(&strip.quad, width, b)),
                turn: strip.turn.quarters(),
                reread: group.reread,
                doubts: group.doubts,
            }
        })
        .collect()
}
