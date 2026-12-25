use super::{
    OcrWord,
    paddle::Reading,
    strip::{self, HEIGHT, Mask, Strip},
};

struct Group {
    text: String,
    from: f32,
    to: f32,
    score: f32,
}

pub fn words(strip: &Strip, reading: &Reading, letters: &[String], line: u32) -> Vec<OcrWord> {
    let mask = Mask::of(&strip.image);
    let blanks = mask.blanks();
    let width = strip.image.width();
    let mut groups: Vec<Group> = Vec::new();
    let mut apart = true;
    for (run, letter) in reading.runs.iter().zip(letters) {
        if letter.trim().is_empty() {
            apart = true;
            continue;
        }
        let centre = (run.start + run.end) as f32 / 2.0 * reading.stride;
        match groups.last_mut().filter(|_| !apart) {
            Some(group) => {
                group.text.push_str(letter);
                group.to = centre;
                group.score = group.score.min(run.score);
            }
            None => groups.push(Group {
                text: letter.clone(),
                from: centre,
                to: centre,
                score: run.score,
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
            }
        })
        .collect()
}
