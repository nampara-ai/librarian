//! Infer local financial fields before admitting any sign. No row labels,
//! known cell rectangles, arithmetic, font families or locale assumptions.
use super::*;
#[path = "grid.rs"]
mod grid;
#[path = "headings.rs"]
mod headings;
#[path = "panels.rs"]
mod panels;

#[derive(Serialize)]
pub(super) struct Evidence {
    bounds: Rect,
    left: Edge,
    right: Edge,
    top: Edge,
    bottom: Edge,
    pub(super) indices: Vec<usize>,
    sign_indices: Vec<usize>,
    ownership: &'static str,
}

#[derive(Clone, Copy, Serialize)]
struct Edge {
    #[serde(rename = "coordinate")]
    x: f32,
    method: &'static str,
    support: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Body,
    Mark(char),
    Other,
}

struct Piece {
    kind: Kind,
    start: usize,
    end: usize,
    bbox: Rect,
    cap: f32,
}

struct Line {
    glyphs: Vec<Glyph>,
    values: Vec<Option<char>>,
    pieces: Vec<Piece>,
    // A physical rule in the gap following a piece takes precedence.
    rules: Vec<Option<(f32, f32)>>,
    baseline: f32,
    em: f32,
}

fn sign(c: char) -> bool {
    matches!(c, '-' | '+' | '(' | ')')
}

// Accept a broken rail only when both ink and whitespace recur on a
// stable period. Test the rhythm across the whole digit band. Neither
// a stem with a hole nor a row of adjacent dots is a vertical rail.
fn periodic(bits: impl Iterator<Item = bool>) -> bool {
    let mut previous = false;
    let mut start = 0;
    let mut n = 0;
    let mut rises = 0;
    let mut low = usize::MAX;
    let mut high = 0;
    let mut first = 0;
    let mut last = 0;
    for (i, ink) in bits.enumerate() {
        n += 1;
        if ink && !previous {
            if rises > 0 {
                let period = i - start;
                low = low.min(period);
                high = high.max(period);
            } else {
                first = i;
            }
            start = i;
            rises += 1;
        }
        if ink {
            last = i;
        }
        previous = ink;
    }
    rises >= 4 && low >= 2 && high <= low + 1 && first < high && n - last <= high
}

// Look for a continuous or regularly dotted vertical stroke, including in whitespace beyond
// the usual height of a digit. Its neighbors must be lighter on both sides.
fn rule(image: &Raster, left: f32, right: f32, base: f32, cap: f32) -> Option<(f32, f32)> {
    let start = ((left * image.sx).ceil() as usize).max(4);
    let end = ((right * image.sx) as usize).min(image.width.saturating_sub(4));
    let y0 = ((base - 1.18 * cap) * image.sy) as usize;
    let y1 = (((base + 0.27 * cap) * image.sy) as usize).min(image.height);
    if start >= end || y1 < y0.saturating_add(10) {
        return None;
    }
    let vertical = |&x: &usize| {
        let mut valid = 0;
        for y in y0..y1 {
            let row = &image.pixels[y * image.stride..];
            if row[x].saturating_add(45) < row[x - 4].min(row[x + 4]) {
                valid += 1;
            }
        }
        let height = y1 - y0;
        valid * 10 >= 9 * height
            || (valid * 4 >= height
                && valid * 4 <= 3 * height
                && periodic((y0..y1).map(|y| {
                    let row = &image.pixels[y * image.stride..];
                    row[x].saturating_add(45) < row[x - 4].min(row[x + 4])
                })))
    };
    let first = (start..end).find(vertical)?;
    let last = (first..end).rfind(vertical)?;
    let unit = |x: usize| (x as f32 + 0.5) / image.sx;
    Some((unit(first), unit(last)))
}

// A small horizontal stroke may have a stem nearly as thick as a dot.
// Require a solid bar across the box and allow it to participate only
// in a column vote, never as a free-standing compact prefix.
fn short_bar(g: &Glyph, image: &Raster, base: f32, cap: f32) -> bool {
    let b = g.bbox;
    b.w >= 1.5 * b.h
        && b.w < 1.75 * b.h
        && b.h < 0.30 * cap
        && (0.19..=0.76).contains(&((base - b.cy()) / cap))
        && Ink::read(image, b).is_some_and(|ink| {
            ink.pixels
                .iter()
                .filter(|row| row[1..11].iter().all(|&v| v))
                .count()
                >= 8
        })
}

// Subpixel placement can make an otherwise identical mark fail the
// density test. Require ink at this location and two clear impressions
// of the same source glyph at the same size and offset on this line.
// Use original votes only. A rescue can never become a new witness.
fn corroborate_dots(gs: &[Glyph], values: &mut [Option<char>], caps: &[f32], image: &Raster) {
    let original = values.to_vec();
    let digit = |i: usize| original[i].is_some_and(|v| v.is_ascii_digit());
    for i in 1..gs.len().saturating_sub(1) {
        let g = &gs[i];
        let b = g.bbox;
        if original[i].is_some()
            || !digit(i - 1)
            || !digit(i + 1)
            || !gs[i - 1].adjacent(g)
            || !g.adjacent(&gs[i + 1])
            || b.h > 0.31 * caps[i]
            || (b.bottom() - g.baseline).abs() > 0.055 * caps[i]
            || !(0.58..=1.65).contains(&(b.w / b.h))
            || Ink::read(image, b).is_none()
        {
            continue;
        }
        let same = |x: f32| x.abs() * image.sx < 0.5;
        let mut dots = 0;
        for j in i.saturating_sub(48)..(i + 49).min(gs.len()) {
            let q = &gs[j];
            if g.raw == q.raw
                && same(b.w - q.bbox.w)
                && same(b.h - q.bbox.h)
                && same(b.bottom() - q.bbox.bottom())
                && (q.bbox.cx() - b.cx()).abs() > caps[i]
                && let Some(v) = original[j]
            {
                if v != '.' {
                    dots = 0;
                    break;
                }
                dots += 1;
            }
        }
        if dots >= 2 {
            values[i] = Some('.');
        }
    }
}

// A hairline in an isolated padded amount can be thinner than the
// normalized ink sampler resolves. Require an uninterrupted horizontal
// stroke between two strips of lighter paper at the mark's own position.
fn hairline(g: &Glyph, image: &Raster, base: f32, cap: f32) -> bool {
    let b = g.bbox;
    if g.object_end.is_none()
        || !(0.19..=0.76).contains(&((base - b.cy()) / cap))
        || !(0.18..=1.58).contains(&(b.w / cap))
        || b.h >= 0.3 * cap
        || b.w < 1.75 * b.h
    {
        return false;
    }
    let l = (b.x * image.sx).ceil() as usize;
    let r = (b.right() * image.sx) as usize;
    let y0 = (b.y * image.sy) as usize;
    let y1 = (b.bottom() * image.sy).ceil() as usize;
    if r < l + 4 || r > image.width || y0 < 3 || y1 + 3 >= image.height {
        return false;
    }
    (y0..y1).any(|y| {
        (l..r).all(|x| {
            let ink = |k: usize| image.pixels[k * image.stride + x];
            ink(y).saturating_add(65) < ink(y0 - 3).min(ink(y1 + 3))
        })
    })
}

fn line(mut glyphs: Vec<Glyph>, image: &Raster) -> Option<Line> {
    glyphs.sort_by(|a, b| a.bbox.cx().total_cmp(&b.bbox.cx()));
    let anchors: Vec<_> = glyphs
        .iter()
        .enumerate()
        .filter(|(_, g)| g.digit.is_some() && g.bbox.h >= 0.42 * g.em && g.bbox.h * image.sy >= 10.)
        .map(|(i, _)| i)
        .collect();
    let reference = &glyphs[*anchors.first()?];
    let (baseline, em) = (reference.baseline, reference.em);
    // Local digit height follows changes of face and size along a row.
    let mut nearest = 0;
    let mut caps = Vec::new();
    let mut values = Vec::new();
    for g in &glyphs {
        let distance = |a: usize| (glyphs[anchors[a]].bbox.cx() - g.bbox.cx()).abs();
        while nearest + 1 < anchors.len() && distance(nearest + 1) < distance(nearest) {
            nearest += 1;
        }
        let d = &glyphs[anchors[nearest]];
        caps.push(d.bbox.h);
        values.push(read_glyph(g, image, d.baseline, d.bbox.h).or_else(|| {
            (short_bar(g, image, d.baseline, d.bbox.h) || hairline(g, image, d.baseline, d.bbox.h))
                .then_some('-')
        }));
    }
    corroborate_dots(&glyphs, &mut values, &caps, image);
    let mut pieces = Vec::new();
    let mut start = 0;
    while start < glyphs.len() {
        let mut end = start + 1;
        let numeric =
            |i: usize| values[i].is_some_and(|c| c.is_ascii_digit() || matches!(c, ',' | '.'));
        let kind = if numeric(start) {
            while end < glyphs.len()
                && numeric(end)
                && glyphs[end - 1].adjacent(&glyphs[end])
                && rule(
                    image,
                    glyphs[end - 1].bbox.right(),
                    glyphs[end].bbox.x,
                    baseline,
                    caps[start],
                )
                .is_none()
            {
                end += 1;
            }
            if values[start..end]
                .iter()
                .any(|c| c.is_some_and(|v| v.is_ascii_digit()))
            {
                Kind::Body
            } else {
                Kind::Other
            }
        } else if let Some(c) = values[start].filter(|c| sign(*c)) {
            Kind::Mark(c)
        } else {
            while end < glyphs.len()
                && values[end].is_none()
                && values[start].is_none()
                && glyphs[end - 1].adjacent(&glyphs[end])
            {
                end += 1;
            }
            Kind::Other
        };
        let bbox = glyphs[start..end]
            .iter()
            .fold(glyphs[start].bbox, |b, g| b.union(&g.bbox));
        pieces.push(Piece {
            kind,
            start,
            end,
            bbox,
            cap: caps[start],
        });
        start = end;
    }
    let rules = pieces
        .windows(2)
        .map(|pair| {
            rule(
                image,
                pair[0].bbox.right(),
                pair[1].bbox.x,
                baseline,
                pair[0].cap,
            )
        })
        .collect();
    let line = Line {
        glyphs,
        values,
        pieces,
        rules,
        baseline,
        em,
    };
    Some(line)
}

// Preserve a printed currency prefix as a separate member of its body.
// For wide gaps require two other rows with the same currency lane and
// right-aligned endpoints. Decide on the unmodified table first.
fn unit_prefix(line: &Line, i: usize) -> bool {
    let u = &line.pieces[i];
    let b = &line.pieces[i + 1];
    if u.kind != Kind::Other
        || u.end != u.start + 1
        || !line.glyphs[u.start].currency()
        || line.values[u.start] != Some(line.glyphs[u.start].raw)
        || b.kind != Kind::Body
        || line.rules[i].is_some()
        || gap(u, b) > 12. * b.cap
    {
        return false;
    }
    if i == 0 || line.rules[i - 1].is_some() {
        return true;
    }
    let prev = &line.pieces[i - 1];
    match prev.kind {
        Kind::Body => gap(prev, u) > b.cap && gap(prev, u) > gap(u, b),
        Kind::Mark(')') => false,
        _ => true,
    }
}

fn attach_units(lines: &mut [Line]) {
    let mut join = Vec::new();
    for (n, row) in lines.iter().enumerate() {
        if row.pieces.len() > 512 {
            continue;
        }
        for i in 0..row.pieces.len().saturating_sub(1) {
            if !unit_prefix(row, i) {
                continue;
            }
            let u = &row.pieces[i];
            let b = &row.pieces[i + 1];
            let near = &lines[n.saturating_sub(16)..(n + 17).min(lines.len())];
            if gap(u, b) <= b.cap
                || near
                    .iter()
                    .filter(|l| {
                        let dy = (l.baseline - row.baseline).abs();
                        dy > b.cap
                            && dy < 24. * row.em
                            && l.pieces.windows(2).enumerate().any(|(j, p)| {
                                unit_prefix(l, j)
                                    && row.glyphs[u.start].raw == l.glyphs[p[0].start].raw
                                    && (p[0].bbox.cx() - u.bbox.cx()).abs() < 0.55 * b.cap
                                    && (p[1].bbox.right() - b.bbox.right()).abs() < 0.55 * b.cap
                            })
                    })
                    .take(2)
                    .count()
                    == 2
            {
                join.push((n, i));
            }
        }
    }
    for (n, i) in join.into_iter().rev() {
        let row = &mut lines[n];
        let u = row.pieces.remove(i);
        row.rules.remove(i);
        row.pieces[i].start = u.start;
        row.pieces[i].bbox = u.bbox.union(&row.pieces[i].bbox);
    }
}

fn rows(mut glyphs: Vec<Glyph>, image: &Raster) -> (Vec<Line>, Vec<headings::Caption>) {
    let mut captions = Vec::new();
    glyphs.sort_by(|a, b| a.baseline.total_cmp(&b.baseline));
    let mut lines = Vec::new();
    let mut group = Vec::<Glyph>::new();
    for g in glyphs {
        if group
            .first()
            .is_some_and(|a| g.baseline - a.baseline > 0.13 * a.em.min(g.em))
        {
            if let Some(c) = headings::caption(&mut group) {
                captions.push(c);
            }
            if let Some(l) = line(std::mem::take(&mut group), image) {
                lines.push(l);
            }
            group.clear();
        }
        group.push(g);
    }
    if let Some(c) = headings::caption(&mut group) {
        captions.push(c);
    }
    if let Some(l) = line(group, image) {
        lines.push(l);
    }
    attach_units(&mut lines);
    (lines, captions)
}

// Count only distinct nearby rows with an independently visible sign and
// a stable digit endpoint. This supports left-aligned accounting signs.
fn aligned_support(near: &[Line], row: &Line, mark: &Piece, body: &Piece) -> usize {
    let leading = mark.start < body.start;
    let tol = 0.55 * body.cap;
    near.iter()
        .filter(|other| {
            if std::ptr::eq(*other, row) || (other.baseline - row.baseline).abs() > 24. * row.em {
                return false;
            }
            other.pieces.windows(2).enumerate().any(|(i, pair)| {
                let (m, b) = if leading {
                    (&pair[0], &pair[1])
                } else {
                    (&pair[1], &pair[0])
                };
                m.kind == mark.kind
                    && b.kind == Kind::Body
                    && other.rules[i].is_none()
                    && (m.bbox.cx() - mark.bbox.cx()).abs() < tol
                    && (b.bbox.right() - body.bbox.right()).abs() < tol
            })
        })
        .count()
}

fn gap(a: &Piece, b: &Piece) -> f32 {
    if a.start < b.start {
        b.bbox.x - a.bbox.right()
    } else {
        a.bbox.x - b.bbox.right()
    }
}

enum Owner {
    Disputed,
    Placeholder,
    Assigned(usize, &'static str),
    Unresolved,
}

// Adapt the independent column votes in Brunel's scan/votes.rs. Here
// native baselines establish the rows. Only distinct occupied positions
// vote. Missing amounts and isolated placeholders give no support.
fn rate(line: &Line, i: usize) -> bool {
    let Some(unit) = line.pieces.get(i + 1) else {
        return false;
    };
    let b = &line.pieces[i];
    b.kind == Kind::Body
        && unit.kind == Kind::Other
        && line.rules[i].is_none()
        && gap(b, unit) < 0.65 * b.cap
        && matches!(line.glyphs[unit.start].raw, '%' | '‰')
}

// An amount and an adjacent percentage may each carry their own minus.
// Cross-check direction against recurring numeric columns, requiring
// both signed and unsigned peer rows. Never manufacture a missing sign.
fn paired_columns(row: &Line, near: &[Line], i: usize) -> bool {
    let left = &row.pieces[i - 1];
    let mark = &row.pieces[i];
    let body = &row.pieces[i + 1];
    let cap = body.cap;
    let Some(percent) = row.pieces.get(i + 3) else {
        return false;
    };
    if mark.kind != Kind::Mark('-')
        || row.pieces[i + 2].kind != Kind::Mark('-')
        || matches!(
            row.glyphs[row.pieces[i + 2].start].raw,
            '\u{2013}' | '\u{2014}'
        )
        || row.rules[i + 2].is_some()
        || gap(&row.pieces[i + 2], percent) > 0.65 * percent.cap
        || !rate(row, i + 3)
        || gap(body, &row.pieces[i + 2]) < cap
        || body.end - body.start < 2
    {
        return false;
    }
    let mut signed = 0;
    let mut plain = 0;
    let mut previous = f32::NEG_INFINITY;
    for peer in near {
        let dy = (peer.baseline - row.baseline).abs();
        if dy < cap || dy > 24. * row.em || peer.pieces.len() < 3 {
            continue;
        }
        let position = |column: &Piece| {
            let mut matches = peer.pieces.iter().enumerate().filter(|(_, p)| {
                p.kind == Kind::Body && (p.bbox.right() - column.bbox.right()).abs() <= cap * 0.65
            });
            let (n, _) = matches.next()?;
            matches.next().is_none().then_some(n)
        };
        let (Some(a), Some(b), Some(c)) = (position(left), position(body), position(percent))
        else {
            continue;
        };
        if !(a < b && b < c && rate(peer, c)) {
            continue;
        }
        // A fragment with a matching endpoint is not an independent
        // column. In particular the preceding decimal point or rate
        // prefix might have failed its ink test.
        if [a, b, c].iter().any(|&j| {
            j > 0
                && peer.pieces[j - 1].kind == Kind::Other
                && gap(&peer.pieces[j - 1], &peer.pieces[j]) < 0.5 * cap
        }) {
            continue;
        }
        let minus = |j: usize| {
            peer.pieces[j].kind == Kind::Mark('-')
                && !matches!(
                    peer.glyphs[peer.pieces[j].start].raw,
                    '\u{2013}' | '\u{2014}'
                )
        };
        // A displayed zero percent can result from rounding either
        // direction. Its lack of a sign carries no directional evidence.
        let pct = &peer.pieces[c];
        if !minus(c - 1)
            && peer.glyphs[pct.start..pct.end]
                .iter()
                .all(|g| matches!(g.raw, '0' | ',' | '.'))
        {
            continue;
        }
        // A split baseline must not cast two votes. A numeric column
        // passing through the mark would give it a competing role.
        if peer.baseline - previous < cap
            || peer.pieces.iter().any(|p| {
                p.kind == Kind::Body && p.bbox.x < mark.bbox.cx() && mark.bbox.cx() < p.bbox.right()
            })
        {
            return false;
        }
        previous = peer.baseline;
        if b == a + 1 && c == b + 1 {
            plain += 1;
        } else if b == a + 2
            && c == b + 2
            && minus(b - 1)
            && minus(c - 1)
            && peer.rules[b - 1].is_none()
            && peer.rules[c - 1].is_none()
            && gap(&peer.pieces[c - 1], &peer.pieces[c]) <= 0.65 * peer.pieces[c].cap
            && (peer.pieces[b - 1].bbox.cx() - mark.bbox.cx()).abs() <= cap * 0.55
        {
            signed += 1;
        } else {
            return false;
        }
    }
    signed > 0 && plain > 0 && signed + plain >= 3
}

// Signs are handled exactly once. In particular, a dash between two
// plausible owners cannot be awarded by the shortest gap alone.
fn owner(row: &Line, near: &[Line], i: usize, c: char, image: &Raster) -> Owner {
    let m = &row.pieces[i];
    // A horizontal dash can introduce prose or a range. Preserve an
    // explicit en or em dash as ambiguous, including next to bare numbers.
    if matches!(row.glyphs[m.start].raw, '\u{2013}' | '\u{2014}') {
        return Owner::Unresolved;
    }
    let bar = row.glyphs[m.start].bbox;
    if c == '-' && bar.w < 1.75 * bar.h {
        let companion = i >= 3
            && row.pieces.get(i + 1).is_some_and(|_| rate(row, i + 1))
            && paired_columns(row, near, i - 2);
        if !(companion
            || i > 0
                && row.pieces[i - 1].kind == Kind::Body
                && row.pieces.get(i + 1).is_some_and(|b| b.kind == Kind::Body)
                && paired_columns(row, near, i))
        {
            return Owner::Unresolved;
        }
    }
    // A search radius bounds proximity evidence, never the reach
    // of a printed sign. Test the adjacent body by independent columns
    // before applying the distance cap.
    if i > 0
        && row.pieces[i - 1].kind == Kind::Body
        && row.rules[i - 1].is_none()
        && row
            .pieces
            .get(i + 1)
            .is_some_and(|b| b.kind == Kind::Body && gap(m, b) >= 12. * b.cap)
        && row.rules[i].is_none()
        && gap(m, &row.pieces[i - 1]) > 0.65 * row.pieces[i - 1].cap
        && paired_columns(row, near, i)
    {
        return Owner::Assigned(i + 1, "columns");
    }
    let eligible = |j: usize| {
        let body = &row.pieces[j];
        body.kind == Kind::Body && row.rules[j.min(i)].is_none() && gap(m, body) < 12. * body.cap
    };
    let left = i.checked_sub(1).filter(|&j| c != '(' && eligible(j));
    let right = (i + 1 < row.pieces.len() && c != ')' && eligible(i + 1)).then_some(i + 1);
    let paired = |j: usize| {
        let other = if i < j { j + 1 } else { j.wrapping_sub(1) };
        row.pieces.get(other).is_some_and(|e| {
            e.kind == Kind::Mark(if i < j { ')' } else { '(' })
                && row.rules[other.min(j)].is_none()
                && gap(e, &row.pieces[j]) < 12. * row.pieces[j].cap
        })
    };
    let lane = |j: usize| {
        // A recurring column of standalone +/- operators, or a dash in
        // a column where other rows have digits, gives conflicting evidence.
        let b = &row.pieces[j];
        c == '-'
            && i < j
            && aligned_support(near, row, m, b) > 0
            && !near.iter().any(|l| {
                (l.baseline - row.baseline).abs() <= 24. * row.em
                    && l.pieces.iter().any(|p| {
                        let x = m.bbox.cx();
                        match p.kind {
                            Kind::Mark('+') => (p.bbox.cx() - x).abs() < b.cap,
                            Kind::Body => p.bbox.x < x && x < p.bbox.right(),
                            _ => false,
                        }
                    })
            })
    };
    let assign = |j: usize| {
        let b = &row.pieces[j];
        let space = gap(m, b);
        if matches!(c, '(' | ')') {
            return if paired(j) {
                Owner::Assigned(j, "paired")
            } else {
                Owner::Unresolved
            };
        }
        // A hyphen in an identifier can be as close as a true minus.
        // Check the other side for a neighboring word before claiming it.
        let outside = if j > i { i.checked_sub(1) } else { Some(i + 1) };
        if let Some(k) = outside.filter(|&k| k < row.pieces.len()) {
            let p = &row.pieces[k];
            let ch = if k < i { p.end - 1 } else { p.start };
            if p.kind == Kind::Other
                && row.rules[k.min(i)].is_none()
                && row.glyphs[ch].raw.is_alphabetic()
                && gap(m, p) <= b.cap
                && !row.glyphs[b.start].currency()
            {
                return Owner::Unresolved;
            }
        }
        if space <= 0.65 * b.cap {
            return Owner::Assigned(j, "compact");
        }
        // Enclosing rails can also disambiguate an isolated printed sign.
        let low = i.min(j);
        let high = i.max(j);
        if edge(row, near, low, image, b.cap, true).is_some_and(|e| e.method == "rule")
            && edge(row, near, high + 1, image, b.cap, false).is_some_and(|e| e.method == "rule")
        {
            return Owner::Assigned(j, "ruled");
        }
        Owner::Unresolved
    };
    match (left, right) {
        (Some(a), Some(b)) => {
            let ga = gap(m, &row.pieces[a]) / row.pieces[a].cap;
            let gb = gap(m, &row.pieces[b]) / row.pieces[b].cap;
            // A tight rate sign cannot migrate across a wide gutter.
            if ga > 1. && gb <= 0.65 && (rate(row, b) || row.glyphs[row.pieces[b].start].currency())
            {
                return assign(b);
            }
            if ga > 0.65 && gb > 0.65 && paired_columns(row, near, i) {
                return Owner::Assigned(b, "columns");
            }
            // A previous amount already bearing a leading sign cannot
            // accept another trailing sign. Require an independently
            // supported sign lane on the right before resolving the gap.
            let signed_left = a.checked_sub(1).is_some_and(|k| {
                let prev = &row.pieces[k];
                matches!(prev.kind, Kind::Mark('+' | '-'))
                    && row.rules[k].is_none()
                    && (gap(prev, &row.pieces[a]) <= 0.65 * row.pieces[a].cap
                        || (aligned_support(near, row, prev, &row.pieces[a]) > 0
                            && (k == 0
                                || row.pieces[k - 1].kind != Kind::Body
                                || row.rules[k - 1].is_some())))
            });
            if ga > 0.65
                && lane(b)
                && (signed_left || aligned_support(near, row, m, &row.pieces[a]) == 0)
            {
                assign(b)
            } else if ga <= 0.65 && gb > 3. && aligned_support(near, row, m, &row.pieces[b]) == 0 {
                // A fractured right amount may end early. A recurring
                // mark lane still makes suffix ownership ambiguous.
                if near.iter().any(|l| {
                    (l.baseline - row.baseline).abs() > m.cap
                        && l.pieces.iter().any(|p| {
                            p.kind == m.kind && (p.bbox.cx() - m.bbox.cx()).abs() < 0.55 * m.cap
                        })
                }) {
                    return Owner::Unresolved;
                }
                assign(a)
            } else if gb <= 0.65 && ga > 3. && aligned_support(near, row, m, &row.pieces[a]) == 0 {
                assign(b)
            } else {
                Owner::Unresolved
            }
        }
        (Some(j), None) | (None, Some(j)) => assign(j),
        _ => Owner::Unresolved,
    }
}

// Project the open interval between two adjacent printed runs onto
// neighboring baselines. Use a shared blank interval when it exists.
fn edge(
    row: &Line,
    near: &[Line],
    pos: usize,
    image: &Raster,
    cap: f32,
    leading: bool,
) -> Option<Edge> {
    let limit = image.width as f32 / image.sx;
    let low = if pos == 0 {
        0.
    } else {
        row.pieces[pos - 1].bbox.right()
    };
    let high = row.pieces.get(pos).map_or(limit, |p| p.bbox.x);
    if high < low {
        return None;
    }
    let outer = pos == 0 || pos == row.pieces.len();
    let divider = if outer {
        // The exterior wall may be far from a left-aligned short value.
        rule(image, low, high, row.baseline, cap)
    } else {
        row.rules[pos - 1]
    };
    if let Some((a, b)) = divider {
        let x = if leading { b } else { a };
        return Some(Edge {
            x,
            method: "rule",
            support: 1,
        });
    }
    if outer {
        let x = if pos == 0 {
            (high - 2. * cap).max(low)
        } else {
            (low + 2. * cap).min(high)
        };
        return Some(Edge {
            x,
            method: "margin",
            support: 0,
        });
    }
    let center = (low + high) * 0.5;
    let mut a = low;
    let mut b = high;
    let mut support = 0;
    for other in near {
        if std::ptr::eq(other, row) || (other.baseline - row.baseline).abs() > 18. * row.em {
            continue;
        }
        let p = other.pieces.partition_point(|s| s.bbox.cx() < center);
        if p == 0 || p == other.pieces.len() {
            continue;
        }
        let u = other.pieces[p - 1].bbox.right();
        let v = other.pieces[p].bbox.x;
        if u < center && center < v && (u - low).abs().min((v - high).abs()) <= cap {
            a = a.max(u);
            b = b.min(v);
            support += 1;
        }
    }
    Some(if support >= 2 {
        Edge {
            x: (a + b) * 0.5,
            method: "gutter",
            support,
        }
    } else {
        Edge {
            x: center,
            method: "gap",
            support,
        }
    })
}

// Trace both vertical strokes until the first transverse ruling. A tall
// field can span several rows in the next column. Stop at a broken wall
// so a lower table cannot supply the missing side of this one.
fn trace(image: &Raster, field: Rect, above: bool, max_distance: f32) -> Option<Edge> {
    let x0 = (field.x * image.sx) as usize;
    let x1 = (field.right() * image.sx) as usize;
    if x0 < 4 || x1 < x0.saturating_add(16) || x1 >= image.width.saturating_sub(4) {
        return None;
    }
    let mut y = (if above { field.y } else { field.bottom() } * image.sy) as usize;
    let start = y;
    let range = (max_distance * image.sy).ceil() as usize;
    let mut breaks = 0;
    let tolerance = (2. * image.sy).ceil() as usize;
    while y >= 3 && y < image.height.saturating_sub(3) && y.abs_diff(start) <= range {
        let row = &image.pixels[y * image.stride..];
        let vertical = |x: usize| row[x].saturating_add(45) < row[x - 4].min(row[x + 4]);
        if vertical(x0) && vertical(x1) {
            breaks = 0;
        } else {
            breaks += 1;
            if breaks > tolerance {
                break;
            }
        }
        // Exclude the corners, where crossing strokes have no local contrast.
        if transverse(image, y, x0 + 4, x1 - 3) {
            return Some(Edge {
                x: (y as f32 + 0.5) / image.sy,
                method: "rule",
                support: 1,
            });
        }
        y = if above { y - 1 } else { y + 1 };
    }
    None
}

fn transverse(image: &Raster, y: usize, start: usize, end: usize) -> bool {
    let mut misses = 0;
    for x in start..end {
        let sample = |r: usize| image.pixels[r * image.stride + x];
        // A heavy line may be wider than the short sample interval.
        let dark = sample(y).saturating_add(45);
        if dark >= sample(y - 3).min(sample(y + 3))
            && (y < 5 || y + 5 >= image.height || dark >= sample(y - 5).min(sample(y + 5)))
        {
            misses += 1;
            if misses * 10 > end - start {
                return false;
            }
        }
    }
    true
}

// Search outward from the ink for horizontal rulings. On open forms use
// half of the local interline space, bounded to avoid spanning blank rows.
fn horizontal(
    image: &Raster,
    near: &[Line],
    row: &Line,
    bbox: Rect,
    cap: f32,
    above: bool,
    ruled: bool,
) -> Edge {
    let limit = image.height as f32 / image.sy;
    let mut margin = 0.6 * cap;
    let mut search = 4.0 * cap;
    let mut support = 0;
    let anchor = if above { bbox.y } else { bbox.bottom() };
    for line in near {
        if std::ptr::eq(row, line) {
            continue;
        }
        for p in &line.pieces {
            if p.bbox.right() <= bbox.x || p.bbox.x >= bbox.right() {
                continue;
            }
            let gap = if above {
                anchor - p.bbox.bottom()
            } else {
                p.bbox.y - anchor
            };
            if gap > 0. {
                search = search.min(gap);
            }
            if gap > 0. && gap * 0.5 < margin {
                margin = gap * 0.5;
                support = 1;
            }
        }
    }
    if ruled && let Some(edge) = trace(image, bbox, above, limit) {
        return edge;
    }
    let x0 = (bbox.x * image.sx).ceil() as usize;
    let x1 = ((bbox.right() * image.sx) as usize).min(image.width);
    let center = (anchor * image.sy) as i32;
    if !ruled && x1 >= x0.saturating_add(8) {
        for step in 1..=(search * image.sy).ceil() as i32 {
            let y = if above { center - step } else { center + step };
            if y < 3 || y + 3 >= image.height as i32 {
                break;
            }
            let y = y as usize;
            if transverse(image, y, x0, x1) {
                return Edge {
                    x: (y as f32 + 0.5) / image.sy,
                    method: "rule",
                    support: 1,
                };
            }
        }
    }
    let x = if above {
        (anchor - margin).max(0.)
    } else {
        (anchor + margin).min(limit)
    };
    Edge {
        x,
        method: if support == 0 { "margin" } else { "row" },
        support,
    }
}

// Whitespace may group digits within one amount. Without a divider,
// do not turn the groups into independent readings. A visible wall
// is checked by the caller. Withhold both groups together.
fn possible_group(row: &Line, a: &Piece, b: &Piece) -> bool {
    let (l, r) = if a.start < b.start { (a, b) } else { (b, a) };
    if gap(l, r) > row.glyphs[l.end - 1].em.min(row.glyphs[r.start].em)
        || row.glyphs[r.start].currency()
    {
        return false;
    }
    let digit = |v: &&Option<char>| v.is_some_and(|c| c.is_ascii_digit());
    let prefix = row.values[l.start..l.end]
        .iter()
        .rev()
        .take_while(digit)
        .count();
    let tail = row.values[r.start..r.end].iter().take_while(digit).count();
    (1..=3).contains(&prefix) && tail == 3
}

// A distant placeholder may occupy the right edge of an independent
// numeric column. Require peers for both endpoints, even on schedules
// where the two columns alternate. Reject any numeric run spanning both.
// No vote can attach the placeholder or turn it into a numeric zero.
fn separate_slot(row: &Line, near: &[Line], mark: &Piece, body: &Piece) -> bool {
    if mark.kind != Kind::Mark('-') {
        return false;
    }
    let cap = body.cap;
    let mut marker = 0;
    let mut amount = 0;
    let mut previous = f32::NEG_INFINITY;
    for peer in near {
        let dy = (peer.baseline - row.baseline).abs();
        if dy < cap || dy > 24. * row.em || peer.baseline - previous < cap {
            continue;
        }
        let (mut m, mut a) = (false, false);
        for p in &peer.pieces {
            if p.kind != Kind::Body || (p.cap - cap).abs() > 0.25 * cap {
                continue;
            }
            let at_amount = (p.bbox.right() - body.bbox.right()).abs() <= 0.65 * cap;
            let at_mark = (p.bbox.right() - mark.bbox.right()).abs() <= cap;
            let overlaps = |x: f32| p.bbox.x < x && x < p.bbox.right();
            if (at_amount && (a || overlaps(mark.bbox.cx())))
                || (at_mark && (m || overlaps(body.bbox.cx())))
            {
                return false;
            }
            m |= at_mark && p.end - p.start >= 2;
            a |= at_amount;
        }
        if m || a {
            previous = peer.baseline;
        }
        marker += usize::from(m);
        amount += usize::from(a);
    }
    marker >= 2 && amount >= 2
}

fn assemble(
    row: &Line,
    near: &[Line],
    image: &Raster,
    page: u32,
    pos: usize,
    owners: &[Option<Owner>],
) -> Option<Amount> {
    let body = &row.pieces[pos];
    if grid::crossed(row, pos) {
        return None;
    }
    let mut first = pos;
    let mut last = pos;
    let mut ownership = "unsigned";
    for j in [pos.checked_sub(1), Some(pos + 1)].into_iter().flatten() {
        let Some(p) = row.pieces.get(j) else { continue };
        if row.rules[pos.min(j)].is_some() {
            continue;
        }
        match owners[j].as_ref() {
            Some(Owner::Disputed) => return None,
            Some(Owner::Assigned(i, reason)) if *i == pos => {
                ownership = reason;
                first = first.min(j);
                last = last.max(j);
            }
            Some(Owner::Unresolved)
                if j == pos + 1
                    && ownership == "padded"
                    && grid::outside_signed(row, near, pos) => {}
            Some(Owner::Unresolved)
                if gap(p, body) < 12. * body.cap
                    || (matches!(p.kind, Kind::Mark('-' | '+'))
                        && !separate_slot(row, near, p, body)) =>
            {
                return None;
            }
            None if p.kind == Kind::Body && possible_group(row, body, p) => return None,
            None if p.kind == Kind::Other => {
                let g = if j < pos {
                    &row.glyphs[p.end - 1]
                } else {
                    &row.glyphs[p.start]
                };
                // A currency symbol can hide a sign immediately outside it.
                // Do not offer a bare magnitude when the unit intervenes.
                if g.currency() {
                    let other = if j < pos {
                        j.checked_sub(1)
                    } else {
                        Some(j + 1)
                    };
                    if let Some(k) = other.filter(|&k| k < row.pieces.len())
                        && row.rules[j.min(k)].is_none()
                    {
                        let q = &row.pieces[k];
                        let index = if k < j { q.end - 1 } else { q.start };
                        if matches!(q.kind, Kind::Mark(_))
                            || detached(&row.glyphs[index], image, row.baseline, body.cap, k < j)
                        {
                            return None;
                        }
                    }
                } else if gap(p, body) < 0.5 * body.cap
                    || (p.end == p.start + 1
                        && (detached(g, image, row.baseline, body.cap, j < pos)
                            || (gap(p, body) < 4. * body.cap
                                && g.bbox.h < 0.9 * body.cap
                                && g.bbox.cy() < row.baseline)))
                {
                    return None;
                }
            }
            _ => {}
        }
    }
    // Every separator must be inside the digit run. Brackets must enclose
    // one complete amount. Never join two digit runs merely to fit a column.
    if row.rules[first..last].iter().any(Option::is_some) {
        return None;
    }
    let start = row.pieces[first].start;
    let end = row.pieces[last].end;
    if end - start > 48 {
        return None;
    }
    let left = edge(row, near, first, image, body.cap, true)?;
    let right = edge(row, near, last + 1, image, body.cap, false)?;
    let glyphs = &row.glyphs[start..end];
    let bbox = glyphs.iter().fold(glyphs[0].bbox, |b, g| b.union(&g.bbox));
    if left.x > bbox.x || right.x < bbox.right() {
        return None;
    }
    let printed = |a, b| occupied(image, a, b, row.baseline, body.cap);
    // An erased character may leave no text object at all. Examine the
    // entire adjacent gap up to a real rule or the next printed token.
    let start_x = if left.method == "rule" {
        left.x
    } else {
        let x = if first == 0 {
            0.
        } else {
            row.pieces[first - 1].bbox.right()
        };
        x.max(bbox.x - 12. * body.cap)
    };
    let end_x = if right.method == "rule" {
        right.x
    } else {
        row.pieces
            .get(last + 1)
            .map_or(image.width as f32 / image.sx, |p| p.bbox.x)
            .min(bbox.right() + 12. * body.cap)
    };
    if printed(start_x, bbox.x)
        || printed(bbox.right(), end_x)
        || glyphs
            .windows(2)
            .any(|g| printed(g[0].bbox.right(), g[1].bbox.x))
    {
        return None;
    }
    let mut original = String::new();
    let mut proposed = String::new();
    let mut changes = Vec::new();
    let mut indices = Vec::new();
    let mut sign_indices = Vec::new();
    for (g, &v) in glyphs.iter().zip(&row.values[start..end]) {
        let c = v?;
        indices.push(g.index);
        if sign(c) {
            sign_indices.push(g.index);
        }
        original.push(g.raw);
        proposed.push(c);
        if c != standard(g.raw) {
            changes.push(Change {
                index: g.index,
                bbox: g.bbox,
                original: g.raw,
                proposed: c,
            });
        }
    }
    if !spelling(&proposed) {
        return None;
    }
    // Require a transverse stroke to span the field between known rails.
    let ruled = left.method == "rule" && right.method == "rule" && right.x - left.x > 4.;
    let span = if ruled {
        Rect::from_edges(left.x, bbox.y, right.x, bbox.bottom())
    } else {
        bbox
    };
    let top = horizontal(image, near, row, span, body.cap, true, ruled);
    let bottom = horizontal(image, near, row, span, body.cap, false, ruled);
    let bounds = Rect::from_edges(left.x, top.x, right.x, bottom.x);
    Some(Amount {
        page,
        bbox,
        original,
        proposed,
        changes,
        cell: Some(Evidence {
            bounds,
            left,
            right,
            top,
            bottom,
            indices,
            sign_indices,
            ownership,
        }),
    })
}

// A wrapped sign may be alone on its baseline and therefore absent
// from every digit line. Check the original painted glyphs before exposing
// any reading from a closed cell. Extra ink can also be a note or another
// value, so never move it onto the number by assumption.
struct Center {
    x: f32,
    y: f32,
    index: usize,
}

fn unclaimed<'a>(
    centers: &'a [Center],
    bounds: Rect,
    indices: &'a [usize],
) -> impl Iterator<Item = usize> + 'a {
    let start = centers.partition_point(|c| c.y < bounds.y);
    centers[start..]
        .iter()
        .take_while(move |c| c.y < bounds.bottom())
        .filter(move |c| c.x >= bounds.x && c.x < bounds.right() && !indices.contains(&c.index))
        .map(|c| c.index)
}

// A separately painted minus may have no text object. Inspect the
// upper and lower strips of a closed field, leaving a pixel guard around
// antialiased ink and the border. A shaded strip can be uniform.
fn extra_ink(image: &Raster, field: Rect, run: Rect, mark: Option<Rect>) -> bool {
    let left = ((field.x * image.sx) as usize).saturating_add(4);
    let right = ((field.right() * image.sx) as usize)
        .min(image.width)
        .saturating_sub(3);
    if left >= right {
        return true;
    }
    let top = ((field.y * image.sy) as usize).saturating_add(4);
    let bottom = ((field.bottom() * image.sy) as usize)
        .min(image.height)
        .saturating_sub(3);
    let above = ((run.y * image.sy) as usize).min(bottom).saturating_sub(2);
    let below = ((run.bottom() * image.sy).ceil() as usize)
        .saturating_add(2)
        .max(top);
    for y in (top..above).chain(below..bottom) {
        let start = y * image.stride;
        let strip = &image.pixels[start + left..start + right];
        let light = strip.iter().copied().max().unwrap_or(0);
        if strip
            .iter()
            .enumerate()
            .filter(|&(x, &p)| {
                light.saturating_sub(p) > 60
                    && !mark.is_some_and(|m| {
                        let px = (left + x) as f32 + 0.5;
                        let py = y as f32 + 0.5;
                        px >= m.x * image.sx - 1.
                            && px <= m.right() * image.sx + 1.
                            && py >= m.y * image.sy - 1.
                            && py <= m.bottom() * image.sy + 1.
                    })
            })
            .nth(2)
            .is_some()
        {
            return true;
        }
    }
    false
}

// A sole prefix can wrap vertically inside an enclosing rectangle.
// Require source order, compatible scale, visible minus ink and a unique
// cell. Keep all remaining ink checks active outside that one glyph.
fn supported(
    image: &Raster,
    centers: &[Center],
    strokes: &[Glyph],
    amount: &mut Amount,
    cap: f32,
) -> bool {
    let Some(cell) = &mut amount.cell else {
        return false;
    };
    let enclosed = [cell.left, cell.right, cell.top, cell.bottom]
        .iter()
        .all(|edge| edge.method == "rule");
    if !enclosed {
        return cell.indices.len() > 1;
    }
    let run = amount.bbox;
    let index = {
        let mut rest = unclaimed(centers, cell.bounds, &cell.indices);
        let Some(index) = rest.next() else {
            return !extra_ink(image, cell.bounds, run, None);
        };
        if rest.next().is_some() {
            return false;
        }
        index
    };
    let Ok(pos) = strokes.binary_search_by_key(&index, |g| g.index) else {
        return false;
    };
    let g = &strokes[pos];
    let b = g.bbox;
    let above = b.bottom() < run.y;
    let leading = b.right() <= run.x && run.x - b.right() <= 2. * cap;
    let right_aligned = above && (b.right() - run.right()).abs() <= cap * 0.5;
    if !cell.sign_indices.is_empty()
        || amount.proposed.len() < 2
        || index >= cell.indices[0]
        || !(leading || right_aligned)
        || !(above || b.y > run.bottom())
        || (b.cy() - run.cy()).abs() > 3. * cap
        || b.x < cell.bounds.x
        || b.right() > cell.bounds.right()
        || b.y < cell.bounds.y
        || b.bottom() > cell.bounds.bottom()
        || read_glyph(g, image, g.baseline, cap) != Some('-')
        || extra_ink(image, cell.bounds, run, Some(b))
    {
        return false;
    }
    cell.indices.insert(0, index);
    cell.sign_indices.push(index);
    cell.ownership = "wrapped";
    amount.bbox = run.union(&b);
    amount.original.insert(0, g.raw);
    amount.proposed.insert(0, '-');
    if standard(g.raw) != '-' {
        amount.changes.insert(
            0,
            Change {
                index,
                bbox: b,
                original: g.raw,
                proposed: '-',
            },
        );
    }
    true
}

pub(super) fn read(
    glyphs: Vec<Glyph>,
    image: &Raster,
    status: &mut Page,
    unresolved: &std::collections::BTreeSet<usize>,
) -> Vec<Amount> {
    if glyphs.len() > 20_000 {
        status.skipped = Some("cell_limit");
        return Vec::new();
    }
    let mut centers: Vec<_> = glyphs
        .iter()
        .map(|g| Center {
            x: g.bbox.cx(),
            y: g.bbox.cy(),
            index: g.index,
        })
        .collect();
    centers.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
    let mut strokes: Vec<_> = glyphs
        .iter()
        .filter(|g| {
            g.digit.is_none()
                && g.bbox.w >= 1.75 * g.bbox.h
                && !matches!(g.raw, '\u{2013}' | '\u{2014}')
        })
        .map(|g| Glyph {
            padded: g.padded,
            object_end: g.object_end,
            index: g.index,
            raw: g.raw,
            digit: g.digit,
            bbox: g.bbox,
            em: g.em,
            baseline: g.baseline,
        })
        .collect();
    strokes.sort_unstable_by_key(|g| g.index);
    let (lines, captions) = rows(glyphs, image);
    if lines.iter().any(|l| l.pieces.len() > 512) {
        status.skipped = Some("row_limit");
        return Vec::new();
    }
    let panels = panels::Panels::detect(image, &lines, &centers);
    let mut accepted = Vec::new();
    let mut claims = std::collections::HashMap::<usize, usize>::new();
    for (n, row) in lines.iter().enumerate() {
        let near = &lines[n.saturating_sub(8)..lines.len().min(n + 9)];
        let mut owners: Vec<_> = row
            .pieces
            .iter()
            .enumerate()
            .map(|(i, p)| match p.kind {
                Kind::Mark(c) => Some(owner(row, near, i, c, image)),
                _ => None,
            })
            .collect();
        let grid = &lines[n.saturating_sub(24)..lines.len().min(n + 25)];
        grid::resolve(row, grid, &mut owners);
        headings::check(
            row,
            grid,
            &captions,
            &mut owners,
            &mut status.disputed_signs,
        );
        for (i, piece) in row.pieces.iter().enumerate() {
            if piece.kind != Kind::Body {
                continue;
            }
            status.candidate_runs += 1;
            let Some(mut a) = assemble(row, near, image, status.page, i, &owners) else {
                status.withheld_boundaries += 1;
                continue;
            };
            if !supported(image, &centers, &strokes, &mut a, piece.cap) {
                status.withheld_boundaries += 1;
                continue;
            }
            if let Some(c) = &a.cell {
                for &id in &c.indices {
                    *claims.entry(id).or_default() += 1;
                }
            }
            accepted.push(a);
        }
    }
    // A mark outside the digit baseline might also be claimed on another
    // line. Reject both offers, regardless of PDF stream order.
    let mut changed = Vec::new();
    for a in accepted {
        if a.cell.as_ref().is_some_and(|cell| {
            panels.incomplete(cell)
                || cell
                    .indices
                    .iter()
                    .any(|id| claims[id] != 1 || unresolved.contains(id))
        }) {
            status.withheld_boundaries += 1;
            continue;
        }
        status.readable_runs += 1;
        if a.changes.is_empty() {
            if let Some(items) = status.unchanged.as_mut() {
                items.push(a);
            }
        } else {
            changed.push(a);
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(kind: Kind, start: usize, x: f32, w: f32) -> Piece {
        Piece {
            kind,
            start,
            end: start + 1,
            bbox: Rect::new(x, 10., w, 10.),
            cap: 10.,
        }
    }

    #[test]
    fn a_divider_overrules_proximity_and_an_open_gap_can_be_ambiguous() {
        let img = Raster {
            width: 80,
            height: 40,
            stride: 80,
            pixels: vec![255; 80 * 40],
            sx: 1.,
            sy: 1.,
        };
        let mut row = Line {
            glyphs: (0..3)
                .map(|index| Glyph {
                    padded: false,
                    object_end: None,
                    index,
                    raw: '-',
                    digit: None,
                    baseline: 20.,
                    em: 14.,
                    bbox: Rect::new(28., 12., 4., 2.),
                })
                .collect(),
            values: vec![],
            baseline: 20.,
            em: 14.,
            pieces: vec![
                piece(Kind::Body, 0, 5., 22.),
                piece(Kind::Mark('-'), 1, 28., 4.),
                piece(Kind::Body, 2, 37., 28.),
            ],
            rules: vec![None, None],
        };
        assert!(matches!(owner(&row, &[], 1, '-', &img), Owner::Unresolved));
        row.rules[0] = Some((27.5, 27.5));
        assert!(matches!(
            owner(&row, &[], 1, '-', &img),
            Owner::Assigned(2, _)
        ));
        row.rules[1] = Some((35., 35.));
        assert!(matches!(owner(&row, &[], 1, '-', &img), Owner::Unresolved));
    }

    #[test]
    fn a_blank_column_retains_both_vertical_edges_and_a_rule_above_the_row() {
        let mut img = Raster {
            width: 80,
            height: 40,
            stride: 80,
            pixels: vec![255; 80 * 40],
            sx: 1.,
            sy: 1.,
        };
        for y in 0..40 {
            for x in [14, 32] {
                img.pixels[y * 80 + x] = 20;
            }
        }
        img.pixels[5 * 80..6 * 80].fill(20);
        assert_eq!(rule(&img, 10., 36., 20., 10.), Some((14.5, 32.5)));
        assert!(rule(&img, 37., 75., 20., 10.).is_none());
        let row = Line {
            glyphs: vec![],
            values: vec![],
            pieces: vec![],
            rules: vec![],
            baseline: 20.,
            em: 14.,
        };
        let edge = horizontal(
            &img,
            &[],
            &row,
            Rect::new(42., 10., 26., 10.),
            10.,
            true,
            false,
        );
        assert_eq!(edge.method, "rule");
        assert_eq!(edge.x, 5.5);
    }

    #[test]
    fn trace_follows_tall_walls_and_rejects_a_broken_enclosure() {
        let mut img = Raster {
            width: 80,
            height: 180,
            stride: 80,
            pixels: vec![255; 80 * 180],
            sx: 1.,
            sy: 1.,
        };
        let field = Rect::new(10.5, 100., 60., 12.);
        for y in 7..=170 {
            for x in [10, 70] {
                img.pixels[y * 80 + x] = 20;
            }
        }
        for y in [7, 170] {
            img.pixels[y * 80 + 10..y * 80 + 71].fill(20);
        }
        img.pixels[72 * 80 + 10..72 * 80 + 38].fill(20);
        assert_eq!(trace(&img, field, true, 180.).unwrap().x, 7.5);
        assert_eq!(trace(&img, field, false, 180.).unwrap().x, 170.5);
        assert!(trace(&img, field, true, 20.).is_none());
        for y in 40..65 {
            img.pixels[y * 80 + 70] = 255;
        }
        assert!(trace(&img, field, true, 180.).is_none());
    }

    #[test]
    fn an_isolated_line_still_owns_ink_inside_the_box() {
        let bounds = Rect::new(20., 20., 60., 40.);
        let centers = [
            Center {
                x: 74.,
                y: 15.,
                index: 5,
            },
            Center {
                x: 74.,
                y: 26.,
                index: 6,
            },
            Center {
                x: 18.,
                y: 29.,
                index: 7,
            },
            Center {
                x: 61.,
                y: 49.,
                index: 8,
            },
            Center {
                x: 74.,
                y: 60.,
                index: 9,
            },
        ];
        assert_eq!(unclaimed(&centers, bounds, &[8]).collect::<Vec<_>>(), [6]);
        assert!(unclaimed(&centers, bounds, &[6, 8]).next().is_none());
    }

    #[test]
    fn a_graphic_in_either_strip_blocks_a_bare_number_on_shaded_paper() {
        let mut img = Raster {
            width: 64,
            height: 70,
            stride: 64,
            pixels: vec![208; 64 * 70],
            sx: 1.,
            sy: 1.,
        };
        let field = Rect::new(3., 3., 58., 64.);
        let run = Rect::new(15., 32., 32., 9.);
        img.pixels[34 * 64 + 15..34 * 64 + 47].fill(0);
        img.pixels[3 * 64 + 3..3 * 64 + 62].fill(0);
        assert!(!extra_ink(&img, field, run, None));
        for y in [18, 52] {
            let line = y * 64 + 45..y * 64 + 53;
            img.pixels[line.clone()].fill(54);
            assert!(extra_ink(&img, field, run, None));
            img.pixels[line].fill(208);
        }
    }

    #[test]
    fn paired_votes_need_distinct_baselines_and_both_sign_states() {
        fn sample(y: f32, signed: bool, rate_signed: bool) -> Line {
            let mut items = vec![(Kind::Body, '1', 0., 28.)];
            if signed {
                items.push((Kind::Mark('-'), '-', 45., 3.));
            }
            items.push((Kind::Body, '2', 75., 32.));
            if rate_signed {
                items.push((Kind::Mark('-'), '-', 145., 3.));
            }
            items.extend([(Kind::Body, '3', 149., 18.), (Kind::Other, '%', 168., 8.)]);
            let mut pieces = Vec::new();
            let mut glyphs = Vec::new();
            for (kind, ch, x, w) in items {
                let mut p = piece(kind, glyphs.len(), x, w);
                let count = if kind == Kind::Body { 2 } else { 1 };
                for _ in 0..count {
                    glyphs.push(Glyph {
                        padded: false,
                        object_end: None,
                        index: glyphs.len(),
                        raw: ch,
                        digit: ch.is_ascii_digit().then_some(ch),
                        baseline: y,
                        em: 14.,
                        bbox: p.bbox,
                    });
                }
                p.end = glyphs.len();
                pieces.push(p);
            }
            Line {
                glyphs,
                baseline: y,
                em: 14.,
                rules: vec![None; pieces.len() - 1],
                pieces,
                values: vec![],
            }
        }
        let row = sample(60., true, true);
        let mut peers = [
            sample(10., true, true),
            sample(26., true, true),
            sample(42., true, true),
        ];
        assert!(!paired_columns(&row, &peers, 1));
        peers[0] = sample(10., false, false);
        assert!(paired_columns(&row, &peers, 1));
        peers[1] = sample(11., true, true);
        assert!(!paired_columns(&row, &peers, 1));
        peers[1] = sample(26., true, false);
        assert!(!paired_columns(&row, &peers, 1));
    }

    #[test]
    fn amount_text_accepts_a_rounded_full_turn_when_cells_are_enabled() {
        for a in [0., -0.2, 0.2, 359.9, 360., -360.] {
            assert!(horizontal_text(a, true));
        }
        for a in [1., 89., 180., 270., 359., f32::NAN] {
            assert!(!horizontal_text(a, true));
        }
        assert!(!horizontal_text(360., false));
    }

    #[test]
    fn currency_lanes_require_two_other_rows_and_no_intervening_wall() {
        fn sample(y: f32) -> Line {
            let pieces = vec![
                piece(Kind::Other, 0, 8., 4.),
                piece(Kind::Body, 1, 48., 10.),
            ];
            let glyphs = pieces
                .iter()
                .enumerate()
                .map(|(index, p)| Glyph {
                    padded: false,
                    object_end: None,
                    index,
                    raw: if index == 0 { '£' } else { '4' },
                    digit: (index == 1).then_some('4'),
                    bbox: p.bbox,
                    baseline: y,
                    em: 14.,
                })
                .collect();
            Line {
                pieces,
                glyphs,
                values: vec![Some('£'), Some('4')],
                rules: vec![None],
                baseline: y,
                em: 14.,
            }
        }
        let mut sparse = [sample(10.), sample(28.)];
        attach_units(&mut sparse);
        assert!(sparse.iter().all(|l| l.pieces.len() == 2));
        let mut dense = [sample(10.), sample(28.), sample(46.), sample(64.)];
        dense[3].rules[0] = Some((26., 27.));
        attach_units(&mut dense);
        assert!(
            dense[..3]
                .iter()
                .all(|l| l.pieces.len() == 1 && l.pieces[0].start == 0 && l.pieces[0].end == 2)
        );
        assert_eq!(dense[3].pieces.len(), 2);
    }

    #[test]
    fn recurring_dash_before_plain_numbers_has_no_directional_witness() {
        let img = Raster {
            width: 80,
            height: 100,
            stride: 80,
            pixels: vec![255; 8000],
            sx: 1.,
            sy: 1.,
        };
        let lines = [20., 40., 60., 80.].map(|y| {
            let mut pieces = vec![
                piece(Kind::Mark('-'), 0, 12., 5.),
                piece(Kind::Body, 1, 38., 17.),
            ];
            pieces[0].bbox = Rect::new(12., y - 5., 5., 2.);
            let glyphs = pieces
                .iter()
                .enumerate()
                .map(|(index, p)| Glyph {
                    padded: false,
                    object_end: None,
                    index,
                    raw: if index == 0 { '-' } else { '5' },
                    digit: (index == 1).then_some('5'),
                    bbox: p.bbox,
                    baseline: y,
                    em: 14.,
                })
                .collect();
            Line {
                pieces,
                glyphs,
                values: vec![Some('-'), Some('5')],
                rules: vec![None],
                baseline: y,
                em: 14.,
            }
        });
        for row in &lines {
            assert!(matches!(
                owner(row, &lines, 0, '-', &img),
                Owner::Unresolved
            ));
        }
    }

    #[test]
    fn a_gap_can_be_a_group_separator() {
        let pieces = vec![
            piece(Kind::Body, 0, 10., 10.),
            piece(Kind::Body, 2, 26., 32.),
        ];
        let glyphs = "48391.04"
            .chars()
            .enumerate()
            .map(|(index, raw)| Glyph {
                padded: false,
                object_end: None,
                index,
                raw,
                digit: raw.is_ascii_digit().then_some(raw),
                bbox: Rect::new(index as f32 * 6., 10., 5., 10.),
                baseline: 20.,
                em: 12.,
            })
            .collect();
        let mut row = Line {
            pieces,
            glyphs,
            values: "48391.04".chars().map(Some).collect(),
            rules: vec![None],
            baseline: 20.,
            em: 12.,
        };
        row.pieces[0].end = 2;
        row.pieces[1].end = row.values.len();
        let grouped = |r: &Line| possible_group(r, &r.pieces[1], &r.pieces[0]);
        assert!(grouped(&row));
        row.values[4] = Some(',');
        assert!(!grouped(&row));
        row.values[4] = Some('1');
        row.pieces[1].bbox.x = 70.;
        assert!(!grouped(&row));
    }

    #[test]
    fn a_distant_placeholder_needs_a_separate_numeric_endpoint() {
        fn sample(y: f32, left: f32, right: f32) -> Line {
            let mut pieces = vec![
                piece(Kind::Body, 0, left - 24., 24.),
                piece(Kind::Body, 3, right - 22., 22.),
            ];
            pieces[0].end = 3;
            pieces[1].end = 6;
            Line {
                glyphs: vec![],
                values: vec![],
                baseline: y,
                em: 14.,
                pieces,
                rules: vec![None],
            }
        }
        let row = sample(90., 60., 228.);
        let mark = piece(Kind::Mark('-'), 0, 55., 4.);
        let b = &row.pieces[1];
        let mut peers = [sample(20., 60., 228.), sample(40., 60., 229.)];
        assert!(separate_slot(&row, &peers, &mark, b));
        peers[1] = sample(21., 60., 228.);
        assert!(!separate_slot(&row, &peers, &mark, b));
        peers[1] = sample(40., 85., 228.);
        assert!(!separate_slot(&row, &peers, &mark, b));
        peers[1] = sample(40., 60., 228.);
        peers[1].pieces[1].bbox = Rect::new(50., 30., 178., 10.);
        assert!(!separate_slot(&row, &peers, &mark, b));
    }

    #[test]
    fn a_rail_needs_repeated_consistent_spacing() {
        assert!(periodic((0..30).map(|n| n % 4 < 2)));
        assert!(!periodic((0..30).map(|n| n < 3 || n > 24)));
        assert!(!periodic(
            (0..30).map(|n| matches!(n, 1 | 6 | 17 | 19 | 25))
        ));
        assert!(!periodic((0..30).map(|n| n < 16 && n % 4 < 2)));
    }
}
