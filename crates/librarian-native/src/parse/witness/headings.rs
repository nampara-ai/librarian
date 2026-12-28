// A dash and an amount can have the same pitch as two independent
// spreadsheet columns. Check the competing layout before emitting either
// sign. An unrelated inventory below a caption cannot supply a positive
// vote for a minus.
use super::*;

struct Label {
    bounds: Rect,
    index: usize,
}

pub(super) struct Caption {
    y: f32,
    labels: Vec<Label>,
}

// Keep the positions of groups of letters on otherwise discarded lines.
// Column names, language and words such as "continued" are never consulted.
pub(super) fn caption(row: &mut [Glyph]) -> Option<Caption> {
    if row.is_empty() || row.iter().any(|g| g.digit.is_some()) {
        return None;
    }
    let y = row[0].baseline;
    row.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    let labels: Vec<_> = row
        .chunk_by(|l, r| r.bbox.x - l.bbox.right() < 0.6 * l.em.min(r.em))
        .filter(|s| s.iter().filter(|g| g.raw.is_alphabetic()).take(2).count() == 2)
        .map(|s| Label {
            index: s[0].index,
            bounds: s.iter().fold(s[0].bbox, |b, g| b.union(&g.bbox)),
        })
        .collect();
    (!labels.is_empty()).then_some(Caption { y, labels })
}

impl Caption {
    fn at(&self, x: f32, cap: f32) -> Option<usize> {
        let mut hits = self.labels.iter().filter(|l| {
            (l.bounds.right() - x).abs() < 0.75 * cap || (l.bounds.cx() - x).abs() < 0.75 * cap
        });
        let index = hits.next()?.index;
        hits.next().is_none().then_some(index)
    }
}

// Require a header at both amount positions before treating a change of
// section as evidence against carrying a remote conflict into this row.
fn partner(row: &Line, body: usize) -> Option<&Piece> {
    let pair = |j: usize| {
        row.pieces.get(j).filter(|p| {
            j > 0
                && p.kind == Kind::Body
                && row.pieces[j - 1].kind == Kind::Mark('-')
                && row.rules[j - 1].is_none()
        })
    };
    pair(body + 2).or_else(|| body.checked_sub(2).and_then(pair))
}

// A repeating dash, number, dash, number with four equally spaced
// right edges has two readings. The numeric rows alone cannot decide
// between two amounts and four fields with two missing values.
fn alternating(row: &Line, i: usize) -> bool {
    let aligned = |start: usize| {
        let Some([m, a, n, b]) = row.pieces.get(start..start + 4) else {
            return false;
        };
        if (m.kind, a.kind, n.kind, b.kind)
            != (Kind::Mark('-'), Kind::Body, Kind::Mark('-'), Kind::Body)
        {
            return false;
        }
        let pitch = (b.bbox.right() - m.bbox.right()) / 3.;
        let cap = a.cap.min(b.cap);
        (a.bbox.right() - m.bbox.right() - pitch).abs() <= cap
            && (b.bbox.right() - n.bbox.right() - pitch).abs() <= cap
            && (n.bbox.right() - a.bbox.right() - pitch).abs() <= cap
    };
    aligned(i) || i.checked_sub(2).is_some_and(aligned)
}

pub(super) fn check(
    row: &Line,
    peers: &[Line],
    captions: &[Caption],
    owners: &mut [Option<Owner>],
    disputes: &mut Vec<Dispute>,
) {
    let boundary = captions.partition_point(|c| c.y < row.baseline);
    let above = &captions[boundary.saturating_sub(8)..boundary];
    for (i, owner) in owners.iter_mut().enumerate() {
        let Some(Owner::Assigned(j, rule @ ("sequence" | "parallel"))) = *owner else {
            continue;
        };
        if j != i + 1 {
            continue;
        }
        let mark = &row.pieces[i];
        let body = &row.pieces[j];
        let cap = body.cap;
        let x = mark.bbox.right();
        let end = body.bbox.right();
        let header = above.iter().rev().find(|c| {
            row.baseline - c.y <= 24. * row.em && c.labels.len() >= 2 && c.at(end, cap).is_some()
        });
        let field = header.and_then(|h| h.at(x, cap).filter(|&l| Some(l) != h.at(end, cap)));
        let paired = header.is_some_and(|h| {
            partner(row, j).is_some_and(|b| {
                h.at(b.bbox.right(), cap)
                    .is_some_and(|l| Some(l) != h.at(end, cap))
            })
        });
        let mut conflict = field.map(|index| ("column_heading", Some(index)));
        if conflict.is_none() {
            // Search for an occupied slot independently of the expected
            // amount endpoints. A row with both amounts absent can be the
            // decisive counterexample. White space cannot split the table.
            for p in peers {
                let dy = (row.baseline - p.baseline).abs();
                if dy < cap || dy > 24. * row.em {
                    continue;
                }
                let Some(other) = p.pieces.iter().find(|b| {
                    b.kind == Kind::Body
                        && (b.cap - cap).abs() <= 0.25 * cap
                        && (b.bbox.right() - x).abs() < 0.65 * cap
                }) else {
                    continue;
                };
                let lo = captions.partition_point(|c| c.y <= p.baseline.min(row.baseline));
                let hi = captions.partition_point(|c| c.y < p.baseline.max(row.baseline));
                if paired
                    && lo < hi
                    && !p
                        .pieces
                        .iter()
                        .any(|b| b.kind == Kind::Body && (b.bbox.right() - end).abs() < 0.65 * cap)
                {
                    continue;
                }
                conflict = Some(("occupied_column", Some(p.glyphs[other.start].index)));
                break;
            }
        }
        if conflict.is_none() && !paired && alternating(row, i) {
            conflict = Some(("alternating_columns", None));
        }
        if let Some((reason, witness_index)) = conflict {
            disputes.push(Dispute {
                sign_index: row.glyphs[mark.start].index,
                body_index: row.glyphs[body.start].index,
                rule,
                reason,
                witness_index,
            });
            *owner = Some(Owner::Disputed);
        }
    }
}
