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

fn alike(a: &Line, b: &Line) -> bool {
    (a.size - b.size).abs() < 0.04 * a.size && a.bold == b.bold && a.ink == b.ink
}

/// Find one row of distinct headings for a sequence of neighboring panels.
/// Use the painted bars, before a shared category column widens their frames.
pub fn headings(phrases: &[Phrase], taken: &[bool], panels: &[Frame]) -> Option<Vec<Titles>> {
    let rows = lines(phrases, taken);
    let start = panels.first()?;
    let mut answer: Option<Vec<Titles>> = None;
    for centered in [false, true] {
        let anchor = |f: &Frame| if centered { f.cx() } else { f.x0 };
        let above = |s: &Line, f: &Frame| {
            !s.taken
                && s.size > 0.0
                && s.frame.y1 <= f.y0
                && f.y0 - s.frame.y1 <= 2.5 * s.size
                && (anchor(&s.frame) - anchor(f)).abs() < 0.6 * s.size
        };
        for first in rows.iter().filter(|s| above(s, start)) {
            let mut headings: Vec<Titles> = Vec::new();
            for frame in panels {
                let mut candidates = rows.iter().filter(|s| {
                    above(s, frame) && alike(first, s) && (s.mid - first.mid).abs() < 0.25 * s.size
                });
                let Some(line) = candidates.next() else { break };
                if candidates.next().is_some() {
                    break;
                }
                let (title, ids) = name(phrases, &[line]);
                if title.text.is_empty()
                    || headings
                        .iter()
                        .any(|t| t.title.as_ref().is_some_and(|n| n.text == title.text))
                {
                    break;
                }
                headings.push(Titles {
                    title: Some(title),
                    under: None,
                    phrases: ids,
                });
            }
            if headings.len() == panels.len() {
                if let Some(prev) = &answer
                    && headings
                        .iter()
                        .zip(prev)
                        .any(|(a, b)| a.phrases != b.phrases)
                {
                    return None;
                }
                answer = Some(headings);
            }
        }
    }
    answer
}

/// A line in the type of the running text, where the page has such a text.
fn body(lines: &[Line]) -> Option<&Line> {
    let long: Vec<&Line> = lines.iter().filter(|l| l.chars > 24).collect();
    let weight = |l: &Line| {
        let same = long.iter().filter(|o| alike(o, l));
        same.map(|o| o.chars).sum::<usize>()
    };
    let best = long.iter().take(200).max_by_key(|l| weight(l))?;
    (weight(best) > 400).then_some(best)
}

/// "Figure 3", "Abb. 2:", "2. ..." begin a caption.
fn numbered(text: &str) -> bool {
    text.split_whitespace().take(2).any(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        w.starts_with(|c: char| c.is_ascii_digit()) && w.chars().count() < 4
    })
}

/// A numbered caption can sit above a thick rule or an inset plot.
/// Require the figure designator and a number, enough overlap with this
/// plot, and no competing panel. Do not extend the search for prose.
fn caption(phrases: &[Phrase], line: &Line, frame: &Frame, others: &[Frame]) -> bool {
    let r = line.frame;
    if line.taken
        || !(8..=180).contains(&line.chars)
        || line.size <= 0.0
        || r.x1.min(frame.x1) - r.x0.max(frame.x0) < 0.8 * r.w().min(frame.w())
        || r.w() > 3.5 * frame.w()
        || frame.y0 - r.y1 > 4.0 * line.size
        || others.iter().any(|o| {
            o.y0 < frame.y1
                && o.y1 > frame.y0
                && o.x1.min(r.x1) - o.x0.max(r.x0) > 0.1 * o.w().min(r.w())
        })
    {
        return false;
    }
    let mut tokens = line
        .phrases
        .iter()
        .flat_map(|&i| phrases[i].text.split_whitespace());
    let Some(first) = tokens.next() else {
        return false;
    };
    let Some(id) = tokens.next() else {
        return false;
    };
    let id = id.trim_end_matches(['.', ':']);
    if !matches!(
        first.trim_end_matches('.').to_ascii_lowercase().as_str(),
        "fig"
            | "figure"
            | "chart"
            | "graph"
            | "exhibit"
            | "abb"
            | "figura"
            | "gráfico"
            | "graphique"
    ) || id.len() > 12
        || !id
            .split(['.', '-'])
            .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    let Some(next) = tokens.next() else {
        return false;
    };
    !next.starts_with(char::is_lowercase)
        && std::iter::once(next)
            .chain(tokens)
            .any(|s| s.chars().any(char::is_alphabetic))
        && line
            .phrases
            .last()
            .is_some_and(|&i| !phrases[i].text.trim_end().ends_with(['.', ';', ',']))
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
        if line.frame.cy() > top {
            continue;
        }
        let numbered = blocks.is_empty() && caption(phrases, line, frame, others);
        if !fits(line) && !numbered {
            continue;
        }
        // The first line of a note that goes on inside the chart.
        let note = blocks.is_empty()
            && lines.iter().any(|o| {
                !o.taken
                    && o.frame.cy() > frame.y0
                    && (0.8 * line.size..1.7 * line.size).contains(&(o.mid - line.mid))
                    && alike(o, line)
                    && (o.frame.x0 - line.frame.x0).abs() < 0.5 * line.size
            });
        if note {
            continue;
        }
        // Headings beside each other each belong to a part of the chart.
        let narrow = line.frame.w() < 0.5 * frame.w();
        let beside = lines.iter().any(|o| {
            !o.taken
                && (narrow || o.frame.w() > 0.4 * line.frame.w())
                && o.frame.gap(&line.frame).0 > 1.6 * line.size
                && (o.mid - line.mid).abs() < 0.25 * line.size
                && (o.size - line.size).abs() < 0.05 * line.size
                && o.ink == line.ink
                && o.bold == line.bold
                && o.frame.cx() > frame.x0
                && o.frame.cx() < frame.x1
        });
        if beside {
            break;
        }
        let gap = top - line.frame.y1;
        if gap > reach * line.size && !numbered {
            break;
        }
        let same = blocks.last().and_then(|b| b.last()).is_some_and(|l| {
            (l.size - line.size).abs() < 0.06 * line.size
                && l.bold == line.bold
                && l.ink == line.ink
                && l.mid - line.mid < 1.7 * line.size
                && l.frame.gap(&line.frame).0 <= 0.0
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
        if numbered {
            break;
        }
        reach = 1.3;
    }
    for block in &mut blocks {
        block.reverse();
    }
    // The last line of a paragraph may differ in its shade of black.
    if let [low, high] = &blocks[..]
        && let (Some(next), Some(line)) = (low.first(), high.last())
        && (next.size - line.size).abs() < 0.06 * line.size
        && next.bold == line.bold
        && next.mid - line.mid < 1.7 * line.size
        && next.frame.gap(&line.frame).0 <= 0.0
        && next
            .phrases
            .first()
            .is_some_and(|&p| phrases[p].text.starts_with(char::is_lowercase))
    {
        let whole = [high.clone(), low.clone()].concat();
        blocks = vec![whole];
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
    let body = body(&lines);
    let running = |b: &Vec<&Line>| {
        let text = |l: &Line, last: bool| {
            let p = if last {
                l.phrases.last()
            } else {
                l.phrases.first()
            };
            p.map_or("", |&p| phrases[p].text.trim())
        };
        let (Some(first), Some(last)) = (b.first(), b.last()) else {
            return false;
        };
        let cut = text(first, false).starts_with(char::is_lowercase)
            || text(last, true).ends_with(['-', '\u{2010}', '\u{ad}', ',']);
        body.is_some_and(|o| {
            let dark = |l: &Line| l.ink.is_none_or(|ink| ink.iter().all(|c| *c < 90));
            alike(o, first)
                || (o.size - first.size).abs() < 0.04 * o.size
                    && o.bold == first.bold
                    && dark(o)
                    && dark(first)
        }) && !first.bold
            && (b.len() > 2 || cut)
            && !numbered(text(first, false))
    };
    if let Some(at) = blocks.iter().position(|b| prose(b) || running(b)) {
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
    // The last line of a paragraph.
    let ends = |p: &Phrase| {
        phrases.iter().any(|q| {
            q.text.chars().count() >= 40
                && (q.size - p.size).abs() < 0.04 * p.size
                && (q.frame.x0 - p.frame.x0).abs() < 0.5 * p.size
                && (0.8 * p.size..1.7 * p.size).contains(&(p.mid - q.mid))
        })
    };
    phrases
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            !taken[*i]
                && p.upright()
                && !ends(p)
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

/// A short, centred line immediately outside a row of numeric ticks.
/// Retain the printed words as an axis caption, never as a multiplier.
pub fn below(
    phrases: &[Phrase],
    taken: &[bool],
    lane: Frame,
    region: Frame,
    others: &[Frame],
    tick_size: f32,
) -> Option<(Name, usize)> {
    if lane.cy() <= region.cy() || lane.w() < 6.0 * tick_size || tick_size <= 0.0 {
        return None;
    }
    let mut candidates = phrases.iter().enumerate().filter(|&(i, p)| {
        let f = p.frame;
        !taken[i]
            && p.upright()
            && (0.7 * tick_size..=1.6 * tick_size).contains(&p.size)
            && f.y0 >= lane.y1 + 0.15 * tick_size
            && f.y0 >= region.y1 - 0.2 * tick_size
            && f.y0 - lane.y1 <= 1.5 * tick_size
            && f.w() < lane.w() * 0.75
            && (f.cx() - lane.cx()).abs() <= 0.65 * p.size
            && f.x0 >= lane.x0
            && f.x1 <= lane.x1
            && p.text.chars().count() <= 44
            && !p.text.chars().any(char::is_numeric)
            && !p.text.ends_with(['.', ':', ';', '?', '!'])
            && p.text
                .chars()
                .any(|c| c.is_alphabetic() || matches!(c, '%' | '‰' | '$' | '£' | '€' | '¥'))
    });
    let (i, p) = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    // Leave space for another panel and for a possible second line.
    // A distant, left-aligned source note need not invalidate the label.
    let gap = p.frame.y0 - lane.y1;
    let end = p.frame.y1 + (2. * gap).max(1.4 * p.size);
    let strip = Frame::new(
        lane.x0,
        lane.y1 + 0.05 * tick_size,
        lane.x1,
        p.frame.y1 + 0.5 * p.size,
    );
    let centre = Frame::new(
        p.frame.x0 - 2. * p.size,
        strip.y0,
        p.frame.x1 + 2. * p.size,
        end,
    );
    let possible_panel = Frame::new(
        strip.x0,
        strip.y0,
        strip.x1,
        end.max(p.frame.y1 + 4. * p.size),
    );
    if others.iter().any(|f| f.touches(&possible_panel))
        || phrases
            .iter()
            .enumerate()
            .any(|(j, q)| j != i && (q.frame.touches(&strip) || q.frame.touches(&centre)))
    {
        return None;
    }
    Some((
        Name {
            text: p.text.clone(),
            words: p.words.clone(),
        },
        i,
    ))
}

/// A legend swatch, a rule or another figure can make a centred line
/// ambiguous even when there is no other text on its baseline.
pub fn clear_below(
    scene: &crate::scene::Scene,
    marks: &crate::marks::Marks,
    lane: Frame,
    p: &Phrase,
    region: Frame,
    backdrops: &[usize],
) -> bool {
    let guard = (2. * (p.frame.y0 - lane.y1)).max(1.4 * p.size);
    if scene.height - p.frame.y1 < guard.max(4. * p.size) {
        return false;
    }
    let band = Frame::new(
        lane.x0,
        lane.y1 + 0.05 * p.size,
        lane.x1,
        p.frame.y1 + guard,
    );
    // Some plots are painted on an opaque white sheet. A white patch
    // over a tick or a rule below the scale is not such a sheet.
    let paper = |bar: &crate::marks::Bar| {
        let Some(s) = scene.shapes.get(bar.shape) else {
            return false;
        };
        if backdrops.binary_search(&bar.shape).is_err()
            || s.sheer
            || s.traced
            || s.stroke.is_some()
            || s.fill != Some([255; 3])
            || !s.dash.is_empty()
            || s.runs.len() != 1
        {
            return false;
        }
        let run = &s.runs[0];
        let Some(f) = Frame::around(run.dots.iter().map(|v| (v.x, v.y))) else {
            return false;
        };
        f.finite()
            && run.closed
            && run.is_rectangle(f)
            && s.clip.is_none_or(|clip| clip.contains(&f))
            && f.contains(&lane)
            && f.contains(&region)
            && f.contains(&p.frame)
    };
    !scene.images.iter().any(|f| f.touches(&band))
        && !marks
            .bars
            .iter()
            .any(|b| b.frame.touches(&band) && !paper(b))
        && !marks.spots.iter().any(|b| b.frame.touches(&band))
        && !marks.blobs.iter().any(|b| b.frame.touches(&band))
        && !marks.traces.iter().any(|b| b.frame.touches(&band))
        && !marks.segs.iter().any(|b| b.frame.touches(&band))
}
