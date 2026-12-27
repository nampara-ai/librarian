//! Finds the rhythm of a bar chart: which bars belong to one category.
use crate::scene::Ink;

#[derive(Debug, Clone)]
pub struct Lattice {
    pub pitch: f32,
    /// Middle of each category.
    pub slots: Vec<f32>,
    /// Slot and place within the slot for each column.
    pub place: Vec<(usize, usize)>,
    pub places: usize,
}

pub struct Post {
    pub at: f32,
    pub w: f32,
    pub inks: Vec<Ink>,
}

fn unique(mut at: Vec<f32>, slack: f32) -> Vec<f32> {
    at.sort_by(f32::total_cmp);
    let mut out: Vec<(f32, u32)> = Vec::new();
    for x in at {
        match out.last_mut() {
            Some((mean, n)) if x - *mean <= slack => {
                *mean = (*mean * *n as f32 + x) / (*n + 1) as f32;
                *n += 1;
            }
            _ => out.push((x, 1)),
        }
    }
    out.into_iter().map(|(x, _)| x).collect()
}

fn gaps(at: &[f32]) -> Vec<f32> {
    at.windows(2).map(|w| w[1] - w[0]).collect()
}

pub fn find(posts: &[Post]) -> Lattice {
    let width = posts.iter().map(|p| p.w).fold(f32::MAX, f32::min).max(0.5);
    let slack = 0.3 * width;
    let centres = unique(posts.iter().map(|p| p.at).collect(), slack);
    let index = |at: f32| crate::band::nearest(&centres, at).unwrap_or(0);
    let every = |pitch: f32| Lattice {
        pitch,
        place: posts.iter().map(|p| (index(p.at), 0)).collect(),
        places: 1,
        slots: centres.clone(),
    };
    let steps = gaps(&centres);
    let least = steps.iter().copied().fold(f32::MAX, f32::min);
    if centres.len() < 2 {
        return every(3.0 * width);
    }
    // One colour returns once in every category.
    let mut inks: Vec<Ink> = posts.iter().flat_map(|p| p.inks.clone()).collect();
    inks.sort_unstable();
    inks.dedup();
    let mut rounds: Vec<(usize, f32)> = Vec::new();
    for ink in &inks {
        let own = unique(
            posts
                .iter()
                .filter(|p| p.inks.contains(ink))
                .map(|p| p.at)
                .collect(),
            slack,
        );
        if own.len() >= 2 {
            // The least step, corrected over the length of the chart.
            let mut step = gaps(&own).into_iter().fold(f32::MAX, f32::min);
            for x in &own[1..] {
                let run = x - own[0];
                let n = (run / step).round();
                if n >= 1.0 && (run - n * step).abs() < 0.2 * step {
                    step = run / n;
                }
            }
            rounds.push((own.len(), step));
        }
    }
    let most = rounds.iter().map(|r| r.0).max().unwrap_or(0);
    let pitch = rounds
        .iter()
        .filter(|r| r.0 * 5 >= most * 2)
        .map(|r| r.1)
        .fold(f32::MAX, f32::min);
    if most < 2 || pitch >= f32::MAX || pitch <= 1.05 * least {
        return every(least);
    }
    // Position of each column within the rhythm.
    let phase = |at: f32| ((at - centres[0]) / pitch).rem_euclid(1.0);
    let tolerance = (0.35 * width / pitch).min(0.12);
    let mut phases: Vec<f32> = centres.iter().map(|c| phase(*c)).collect();
    phases.sort_by(f32::total_cmp);
    let mut places: Vec<f32> = Vec::new();
    for p in phases {
        if places.last().is_none_or(|l| p - l > tolerance) {
            places.push(p);
        }
    }
    if places.len() > 1 && 1.0 - places[places.len() - 1] + places[0] <= tolerance {
        places.pop();
    }
    if places.len() < 2 || places.len() > 14 || places.len() * 2 > centres.len() + 1 {
        return cluster(posts, &centres, &steps, least).unwrap_or_else(|| every(least));
    }
    // The widest gap in the cycle parts one category from the next.
    let (mut start, mut widest) = (0, f32::MIN);
    for i in 0..places.len() {
        let before = if i == 0 {
            places[i] + 1.0 - places[places.len() - 1]
        } else {
            places[i] - places[i - 1]
        };
        if before > widest + 0.01 {
            (start, widest) = (i, before);
        }
    }
    places.rotate_left(start);
    let first = places[0];
    let offsets: Vec<f32> = places.iter().map(|p| (p - first).rem_euclid(1.0)).collect();
    let origin = centres[0] + first * pitch;
    let mut place = Vec::new();
    for post in posts {
        let turns = (post.at - origin) / pitch;
        let mut best = (f32::MAX, 0i32, 0usize);
        for (k, off) in offsets.iter().enumerate() {
            let n = (turns - off).round();
            let miss = (turns - off - n).abs();
            if miss < best.0 {
                best = (miss, n as i32, k);
            }
        }
        place.push((best.1, best.2));
    }
    let low = place.iter().map(|p| p.0).min().unwrap_or(0);
    let high = place.iter().map(|p| p.0).max().unwrap_or(0);
    if high - low > 400 {
        return every(least);
    }
    let middle = (offsets.first().copied().unwrap_or(0.0)
        + offsets.last().copied().unwrap_or(0.0))
        / 2.0;
    Lattice {
        pitch,
        slots: (low..=high)
            .map(|n| origin + (n as f32 + middle) * pitch)
            .collect(),
        place: place
            .into_iter()
            .map(|(n, k)| ((n - low) as usize, k))
            .collect(),
        places: offsets.len(),
    }
}

/// Categories set at uneven distances: a gap clearly wider than the others
/// parts them.
fn cluster(posts: &[Post], centres: &[f32], steps: &[f32], least: f32) -> Option<Lattice> {
    let cut = 1.35 * least;
    let mut groups: Vec<Vec<f32>> = vec![vec![centres[0]]];
    for (i, step) in steps.iter().enumerate() {
        if *step > cut {
            groups.push(Vec::new());
        }
        groups.last_mut()?.push(centres[i + 1]);
    }
    let size = groups.iter().map(Vec::len).max()?;
    let even = groups.iter().filter(|g| g.len() == size).count();
    if size < 2 || groups.len() < 2 || even * 3 < groups.len() * 2 {
        return None;
    }
    // Every column of a group has its own colour, or the groups are no
    // categories but sections.
    let ink = |at: f32| {
        posts
            .iter()
            .find(|p| (p.at - at).abs() < 0.3 * least)
            .map(|p| p.inks.clone())
    };
    let full = groups.iter().find(|g| g.len() == size)?;
    for i in 0..size {
        for j in i + 1..size {
            if ink(full[i]) == ink(full[j]) {
                return None;
            }
        }
    }
    let slots: Vec<f32> = groups
        .iter()
        .map(|g| (g[0] + g[g.len() - 1]) / 2.0)
        .collect();
    let pitch = gaps(&slots).into_iter().fold(f32::MAX, f32::min);
    let place = posts
        .iter()
        .map(|p| {
            let slot = groups
                .iter()
                .position(|g| p.at <= g[g.len() - 1] + 0.3 * least)
                .unwrap_or(groups.len() - 1);
            let from_left = groups[slot]
                .iter()
                .position(|c| (c - p.at).abs() < 0.3 * least)
                .unwrap_or(0);
            // A short group keeps the places its colours have elsewhere.
            let k = if groups[slot].len() == size {
                from_left
            } else {
                full.iter()
                    .position(|c| ink(*c).as_ref() == Some(&p.inks))
                    .unwrap_or(from_left)
            };
            (slot, k)
        })
        .collect();
    Some(Lattice {
        pitch,
        slots,
        place,
        places: size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_of_one_category_are_found_by_the_return_of_their_colours() {
        let (a, b) = ([1, 2, 3], [4, 5, 6]);
        let post = |at: f32, ink| Post {
            at,
            w: 8.0,
            inks: vec![ink],
        };
        // The second category lacks its second bar.
        let posts = [
            post(10.0, a),
            post(18.0, b),
            post(40.0, a),
            post(70.0, a),
            post(78.0, b),
        ];
        let found = find(&posts);
        assert_eq!(found.places, 2);
        assert_eq!(found.place, [(0, 0), (0, 1), (1, 0), (2, 0), (2, 1)]);
        assert_eq!(found.slots, [14.0, 44.0, 74.0]);
    }
}
