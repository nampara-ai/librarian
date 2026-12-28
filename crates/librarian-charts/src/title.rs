//! Titles of charts and axes: texts set apart above the chart, and texts along
//! its axes.
use crate::{band::Name, num, scene::Frame, text::Phrase};

#[derive(Debug, Clone)]
struct Line {
    phrases: Vec<usize>,
    frame: Frame,
    size: f32,
    bold: bool,
    ink: Option<[u8; 3]>,
    mid: f32,
    chars: usize,
    /// Part of an axis or a legend.
    taken: bool,
}

/// Upright phrases put together to lines, from top to bottom.
fn lines(phrases: &[Phrase], taken: &[bool]) -> Vec<Line> {
    let mut order: Vec<usize> = (0..phrases.len())
        .filter(|&i| phrases[i].upright())
        .collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&phrases[a], &phrases[b]);
        a.mid
            .total_cmp(&b.mid)
            .then(a.frame.x0.total_cmp(&b.frame.x0))
    });
    let mut out: Vec<Line> = Vec::new();
    for i in order {
        let p = &phrases[i];
        let home = out.iter_mut().rev().take(12).find(|l| {
            l.taken == taken[i]
                && (l.mid - p.mid).abs() < 0.25 * p.size
                && (l.size - p.size).abs() < 0.12 * p.size
                && l.frame.gap(&p.frame).0 < 1.6 * p.size
        });
        match home {
            Some(line) => {
                line.phrases.push(i);
                line.frame = line.frame.union(&p.frame);
                line.chars += p.text.chars().count();
            }
            None => out.push(Line {
                phrases: vec![i],
                frame: p.frame,
                size: p.size,
                bold: p.bold,
                ink: p.ink,
                mid: p.mid,
                chars: p.text.chars().count(),
                taken: taken[i],
            }),
        }
    }
    for line in &mut out {
        line.phrases
            .sort_by(|&a, &b| phrases[a].frame.x0.total_cmp(&phrases[b].frame.x0));
    }
    out
}

fn name(phrases: &[Phrase], lines: &[&Line]) -> (Name, Vec<usize>) {
    let all: Vec<usize> = lines.iter().flat_map(|l| l.phrases.clone()).collect();
    (
        Name {
            text: crate::text::join(all.iter().map(|&p| phrases[p].text.clone())),
            words: all.iter().flat_map(|&p| phrases[p].words.clone()).collect(),
        },
        all,
    )
}

#[derive(Debug, Clone, Default)]
pub struct Titles {
    pub title: Option<Name>,
    pub under: Option<Name>,
    pub phrases: Vec<usize>,
}

/// The title above a chart. `others` are the frames of the other charts.
pub fn above(phrases: &[Phrase], taken: &[bool], frame: &Frame, others: &[Frame]) -> Titles {
    let lines = lines(phrases, taken);
    let fits = |l: &Line| {
        let shared = l.frame.x1.min(frame.x1) - l.frame.x0.max(frame.x0);
        shared > 0.6 * l.frame.w().min(frame.w()) && l.frame.x0 > frame.x0 - 0.12 * frame.w() - 12.0
    };
    let mut blocks: Vec<Vec<&Line>> = Vec::new();
    let mut top = frame.y0;
    let mut reach = 2.4f32;
    for line in lines.iter().rev() {
        if line.taken {
            // A legend may stand between the title and the chart.
            let near = top - line.frame.y1 < 2.4 * line.size && line.frame.cy() < top;
            let shared = line.frame.x1.min(frame.x1) - line.frame.x0.max(frame.x0);
            if near && shared > 0.0 && blocks.is_empty() {
                top = line.frame.y0;
            }
            continue;
        }
        if line.frame.cy() > top || !fits(line) {
            continue;
        }
        let gap = top - line.frame.y1;
        if gap > reach * line.size {
            break;
        }
        let same = blocks.last().and_then(|b| b.last()).is_some_and(|l| {
            (l.size - line.size).abs() < 0.06 * line.size
                && l.bold == line.bold
                && l.ink == line.ink
                && l.mid - line.mid < 1.7 * line.size
        });
        if same {
            if let Some(block) = blocks.last_mut() {
                block.push(line);
            }
        } else {
            if blocks.len() == 2 {
                break;
            }
            blocks.push(vec![line]);
        }
        top = line.frame.y0;
        reach = 1.3;
    }
    for block in &mut blocks {
        block.reverse();
    }
    // A running text ends the search.
    let prose = |b: &Vec<&Line>| {
        let chars: usize = b.iter().map(|l| l.chars).sum();
        let last = b
            .last()
            .and_then(|l| l.phrases.last())
            .is_some_and(|&p| phrases[p].text.trim_end().ends_with(['.', ':', ';']));
        b.len() > 4 || chars > 260 || last && (chars > 90 || b.len() > 1)
    };
    if let Some(at) = blocks.iter().position(prose) {
        blocks.truncate(at);
    }
    // A text that spans the charts beside this one belongs to all of them.
    let wide = |b: &Vec<&Line>| {
        let own = b
            .iter()
            .map(|l| l.frame)
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default();
        others.iter().any(|o| {
            o.y0 < frame.y1
                && o.y1 > frame.y0
                && own.x1.min(o.x1) - own.x0.max(o.x0) > 0.2 * o.w().min(own.w())
        })
    };
    if let Some(at) = blocks.iter().position(wide) {
        blocks.truncate(at);
    }
    let labels = |b: &Vec<&Line>| {
        b.iter()
            .flat_map(|l| &l.phrases)
            .any(|&p| phrases[p].text.chars().any(char::is_alphabetic))
    };
    if let Some(at) = blocks.iter().position(|b| !labels(b)) {
        blocks.truncate(at);
    }
    let mut out = Titles::default();
    match &blocks[..] {
        [] => {}
        [only] => {
            let (title, used) = name(phrases, only);
            out.title = Some(title);
            out.phrases = used;
        }
        [low, high, ..] => {
            let (h, l) = (high[0], low[0]);
            let heads = h.size > 1.04 * l.size || h.bold && !l.bold || h.ink != l.ink;
            let (under, mut used) = name(phrases, low);
            if heads {
                let (title, more) = name(phrases, high);
                out.title = Some(title);
                out.under = Some(under);
                used.extend(more);
            } else {
                out.title = Some(under);
            }
            out.phrases = used;
        }
    }
    out
}

/// The text along a vertical axis: turned text beside the labels, or a short
/// text right above them.
pub fn axis(
    phrases: &[Phrase],
    taken: &[bool],
    lane: &Frame,
    region: &Frame,
) -> Option<(Name, Vec<usize>)> {
    let left = lane.cx() < region.cx();
    let turned = phrases
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            !taken[*i]
                && !p.upright()
                && (p.angle.abs() - 90.0).abs() < 20.0
                && p.frame.cy() > region.y0
                && p.frame.cy() < region.y1
                && if left {
                    p.frame.x1 < lane.x0 + 2.0 && lane.x0 - p.frame.x1 < 30.0
                } else {
                    p.frame.x0 > lane.x1 - 2.0 && p.frame.x0 - lane.x1 < 30.0
                }
        })
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    if !turned.is_empty() && turned.len() <= 3 {
        let mut order = turned;
        order.sort_by(|&a, &b| phrases[a].frame.x0.total_cmp(&phrases[b].frame.x0));
        return Some((
            Name {
                text: crate::text::join(order.iter().map(|&p| phrases[p].text.clone())),
                words: order
                    .iter()
                    .flat_map(|&p| phrases[p].words.clone())
                    .collect(),
            },
            order,
        ));
    }
    // A heading in bold type above plain labels is the title of the chart.
    let bold = phrases
        .iter()
        .filter(|p| lane.touches(&p.frame) && num::read(&p.text).is_some())
        .any(|p| p.bold);
    phrases
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            !taken[*i]
                && p.upright()
                && (bold || !p.bold)
                && num::read(&p.text).is_none()
                && p.text.chars().count() < 45
                && p.frame.y1 < lane.y0 + 1.0
                && lane.y0 - p.frame.y1 < 1.6 * p.size
                && if left {
                    p.frame.x0 < lane.x1 + 2.0
                        && p.frame.x1 > lane.x0 - 4.0
                        && p.frame.x0 > lane.x0 - 40.0
                } else {
                    p.frame.x1 > lane.x0 - 2.0
                        && p.frame.x0 < lane.x1 + 4.0
                        && p.frame.x1 < lane.x1 + 40.0
                }
        })
        .max_by(|a, b| a.1.frame.y1.total_cmp(&b.1.frame.y1))
        .map(|(i, p)| {
            (
                Name {
                    text: p.text.clone(),
                    words: p.words.clone(),
                },
                vec![i],
            )
        })
}
