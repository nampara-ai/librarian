// Supplemental ownership on open grids. Build all votes from the original
// pieces. A recovered field is never allowed to vote for another field.
use super::*;

fn minus(row: &Line, i: usize) -> bool {
    let Some(m) = row.pieces.get(i) else {
        return false;
    };
    m.kind == Kind::Mark('-')
        && m.bbox.w >= 1.75 * m.bbox.h
        && !matches!(row.glyphs[m.start].raw, '\u{2013}' | '\u{2014}')
}

fn number(row: &Line, i: usize) -> bool {
    let Some(b) = row.pieces.get(i) else {
        return false;
    };
    b.kind == Kind::Body
        && b.end - b.start > 1
        && row.values[b.start..b.end]
            .iter()
            .all(|v| v.is_some_and(|c| c.is_ascii_digit() || matches!(c, ',' | '.')))
}

fn at(row: &Line, end: f32, cap: f32) -> Option<usize> {
    let mut found = row.pieces.iter().enumerate().filter(|(_, b)| {
        b.kind == Kind::Body
            && (b.cap - cap).abs() <= 0.25 * cap
            && (b.bbox.right() - end).abs() <= 0.65 * cap
    });
    let i = found.next()?.0;
    found.next().is_none().then_some(i)
}

fn isolated(row: &Line, i: usize) -> bool {
    let m = &row.pieces[i];
    (i == 0 || row.rules[i - 1].is_some() || gap(&row.pieces[i - 1], m) > m.cap)
        && (i + 1 == row.pieces.len()
            || row.rules[i].is_some()
            || gap(m, &row.pieces[i + 1]) > m.cap)
}

// A dash registered at the digit endpoint in other rows may stand
// alone. Require two independent rows in which the neighboring value
// and this column are both occupied. Never emit a numerical zero.
fn placeholder(row: &Line, near: &[Line], i: usize) -> bool {
    let mark = &row.pieces[i];
    if !isolated(row, i) {
        return false;
    }
    let cap = mark.cap;
    let mut count = 0;
    let mut prev = f32::NEG_INFINITY;
    for peer in near {
        if (peer.baseline - row.baseline).abs() < cap || peer.baseline - prev < cap {
            continue;
        }
        let Some(k) = at(peer, mark.bbox.right(), cap) else {
            continue;
        };
        // A printed one-digit zero is also a column endpoint.
        if !number(peer, k) && peer.values[peer.pieces[k].start] != Some('0') {
            continue;
        }
        let matches = |j: usize| {
            row.pieces.get(j).is_some_and(|body| {
                body.kind == Kind::Body
                    && at(peer, body.bbox.right(), cap)
                        .is_some_and(|n| n.abs_diff(k) == 1 && number(peer, n))
            })
        };
        if matches(i.wrapping_sub(1)) || matches(i + 1) {
            prev = peer.baseline;
            count += 1;
        }
    }
    count >= 2
}

fn prefix(row: &Line, i: usize) -> bool {
    minus(row, i) && number(row, i + 1) && row.rules[i].is_none() && isolated(row, i)
}

// Repeated pairs of right-aligned columns can have a matching pitch
// between the left-aligned signs. Require signed and plain baselines,
// unique endpoints and no competing number at either sign position.
fn parallel(row: &Line, near: &[Line], i: usize) -> bool {
    if !prefix(row, i) || !prefix(row, i + 2) {
        return false;
    }
    let a = &row.pieces[i + 1];
    let b = &row.pieces[i + 3];
    let cap = a.cap;
    let dx = b.bbox.right() - a.bbox.right();
    let x = row.pieces[i].bbox.cx();
    let y = row.pieces[i + 2].bbox.cx();
    if (dx - (y - x)).abs() > cap || (a.cap - b.cap).abs() > 0.2 * cap {
        return false;
    }
    let mut prev = f32::NEG_INFINITY;
    let (mut signed, mut plain) = (0, 0);
    for peer in near {
        if (peer.baseline - row.baseline).abs() < cap || peer.baseline - prev < cap {
            continue;
        }
        let (Some(l), Some(r)) = (at(peer, a.bbox.right(), cap), at(peer, b.bbox.right(), cap))
        else {
            continue;
        };
        if peer.pieces.iter().any(|p| {
            p.kind == Kind::Body
                && [x, y]
                    .iter()
                    .any(|z| *z > p.bbox.x - cap * 0.5 && *z < p.bbox.right() + cap * 0.5)
        }) {
            return false;
        }
        if !number(peer, l) || !number(peer, r) {
            continue;
        }
        let aligned = |j: usize, site: f32| {
            j > 0 && prefix(peer, j - 1) && (peer.pieces[j - 1].bbox.cx() - site).abs() < cap * 0.65
        };
        if r == l + 2 && aligned(l, x) && aligned(r, y) {
            signed += 1;
        } else if r == l + 1 && !aligned(l, x) {
            plain += 1;
        } else {
            continue;
        }
        prev = peer.baseline;
    }
    signed >= 1 && plain >= 1 && signed + plain >= 3
}

// Some producers emit the amount first, then paint its left prefix.
// A matching reversal on a second baseline can corroborate a sole
// numeric column. The position of the mark must otherwise be empty.
fn reversed(row: &Line, i: usize) -> bool {
    if !prefix(row, i)
        || i + 2 != row.pieces.len()
        || row.pieces[..i].iter().any(|p| p.kind != Kind::Other)
    {
        return false;
    }
    let b = &row.pieces[i + 1];
    let m = &row.pieces[i];
    let body = &row.glyphs[b.start..b.end];
    let mark = &row.glyphs[m.start];
    let last = &body[body.len() - 1];
    body.len() >= 3
        && body.windows(2).all(|w| w[1].index == w[0].index + 1)
        && (1..=2).contains(&mark.index.saturating_sub(last.index))
        && (mark.em - last.em).abs() <= 0.1 * b.cap
}

fn reversed_column(row: &Line, near: &[Line], i: usize) -> bool {
    if !reversed(row, i) {
        return false;
    }
    let b = &row.pieces[i + 1];
    let x = row.pieces[i].bbox.cx();
    let cap = b.cap;
    let mut prev = f32::NEG_INFINITY;
    let (mut signed, mut plain) = (0, 0);
    for peer in near {
        if (peer.baseline - row.baseline).abs() < cap || peer.baseline - prev < cap {
            continue;
        }
        let Some(j) = at(peer, b.bbox.right(), cap) else {
            continue;
        };
        if j + 1 != peer.pieces.len() || !number(peer, j) {
            continue;
        }
        if peer
            .pieces
            .iter()
            .any(|p| p.kind == Kind::Body && p.bbox.x < x + cap && p.bbox.right() > x - cap)
        {
            return false;
        }
        if j > 0 && reversed(peer, j - 1) && (peer.pieces[j - 1].bbox.cx() - x).abs() < 0.5 * cap {
            signed += 1;
        } else if peer.pieces[..j]
            .iter()
            .all(|p| p.kind == Kind::Other || p.bbox.right() < x - cap)
        {
            plain += 1;
        } else {
            return false;
        }
        prev = peer.baseline;
    }
    signed >= 1 && plain >= 2
}

// A nearby pair of established signed lanes can also support a
// single signed amount. Require both signs on at least two other
// baselines, a plain baseline and a matching adjacent column here.
fn registered(row: &Line, near: &[Line], i: usize) -> bool {
    if !prefix(row, i) {
        return false;
    }
    let m = &row.pieces[i];
    let b = &row.pieces[i + 1];
    let Some(other) = row.pieces.get(i + 2) else {
        return false;
    };
    let cap = b.cap;
    let x = m.bbox.cx();
    let z = other.bbox.right();
    let dx = z - b.bbox.right();
    if dx < 4. * cap || !(number(row, i + 2) || minus(row, i + 2)) {
        return false;
    }
    let mut last = f32::NEG_INFINITY;
    let (mut signed, mut plain) = (0, 0);
    for peer in near {
        if (peer.baseline - row.baseline).abs() < cap || peer.baseline - last < cap {
            continue;
        }
        let (Some(l), Some(r)) = (at(peer, b.bbox.right(), cap), at(peer, z, cap)) else {
            continue;
        };
        if peer.pieces.iter().any(|p| {
            p.kind == Kind::Body && p.bbox.x < x + 0.5 * cap && p.bbox.right() > x - 0.5 * cap
        }) {
            return false;
        }
        if l > 0
            && r == l + 2
            && prefix(peer, l - 1)
            && prefix(peer, r - 1)
            && (peer.pieces[l - 1].bbox.cx() - x).abs() < 0.65 * cap
            && (peer.pieces[r - 1].bbox.cx() - x - dx).abs() < cap
        {
            signed += 1;
        } else if r == l + 1 && (l == 0 || !minus(peer, l - 1)) {
            plain += 1;
        } else {
            continue;
        }
        last = peer.baseline;
    }
    signed >= 2 && plain >= 1
}

// A description may intrude into the printed amount in text-layer
// coordinates. When the apparent intervening word precedes the mark
// in source order, the word cannot certify an unsigned reading.
pub(super) fn crossed(row: &Line, pos: usize) -> bool {
    if pos < 2
        || row.pieces[pos - 1].kind != Kind::Other
        || !minus(row, pos - 2)
        || row.rules[pos - 2..pos].iter().any(Option::is_some)
    {
        return false;
    }
    let mark = &row.glyphs[row.pieces[pos - 2].start];
    let word = &row.pieces[pos - 1];
    let first = &row.glyphs[row.pieces[pos].start];
    (1..=2).contains(&first.index.saturating_sub(mark.index))
        && row.glyphs[word.start..word.end]
            .iter()
            .all(|g| g.index < mark.index)
}

// PDFium may generate a space from a geometric gap. Count an actual
// space in the source only, followed immediately by a contiguous value.
fn padded(row: &Line, i: usize) -> bool {
    if !prefix(row, i) {
        return false;
    }
    let b = &row.pieces[i + 1];
    let body = &row.glyphs[b.start..b.end];
    let m = &row.glyphs[row.pieces[i].start];
    m.padded
        && body.len() >= 3
        && m.index + 2 == body[0].index
        && (m.em - body[0].em).abs() <= 0.1 * b.cap
        && body.windows(2).all(|w| w[1].index == w[0].index + 1)
}

fn padded_column(row: &Line, near: &[Line], i: usize) -> bool {
    if !padded(row, i) {
        return false;
    }
    let x = row.pieces[i].bbox.cx();
    let end = row.pieces[i + 1].bbox.right();
    let cap = row.pieces[i + 1].cap;
    let mut prev = f32::NEG_INFINITY;
    let (mut signed, mut plain) = (0, 0);
    for peer in near {
        if (peer.baseline - row.baseline).abs() < cap || peer.baseline - prev < cap {
            continue;
        }
        let Some(j) = at(peer, end, cap) else {
            continue;
        };
        if peer.pieces.iter().any(|p| match p.kind {
            Kind::Body => p.bbox.x < x + 0.5 * cap && p.bbox.right() > x - 0.5 * cap,
            Kind::Mark('+') => (p.bbox.cx() - x).abs() < cap,
            _ => false,
        }) {
            return false;
        }
        if !number(peer, j) {
            continue;
        }
        if j > 0 && padded(peer, j - 1) && (peer.pieces[j - 1].bbox.cx() - x).abs() < 0.5 * cap {
            signed += 1;
        } else if j == 0 || peer.pieces[j - 1].bbox.right() < x - cap {
            plain += 1;
        } else {
            continue;
        }
        prev = peer.baseline;
    }
    signed >= 1 && plain >= 2
}

pub(super) fn resolve(row: &Line, near: &[Line], owners: &mut [Option<Owner>]) {
    for i in 0..row.pieces.len() {
        if !matches!(owners[i], Some(Owner::Unresolved)) || !minus(row, i) {
            continue;
        }
        if placeholder(row, near, i) {
            owners[i] = Some(Owner::Placeholder);
        } else if matches!(owners.get(i + 2), Some(Some(Owner::Unresolved)))
            && parallel(row, near, i)
            && !placeholder(row, near, i + 2)
        {
            owners[i] = Some(Owner::Assigned(i + 1, "parallel"));
            owners[i + 2] = Some(Owner::Assigned(i + 3, "parallel"));
        } else if registered(row, near, i) {
            owners[i] = Some(Owner::Assigned(i + 1, "parallel"));
        } else if reversed_column(row, near, i) {
            owners[i] = Some(Owner::Assigned(i + 1, "reversed"));
        } else if padded_column(row, near, i) {
            owners[i] = Some(Owner::Assigned(i + 1, "padded"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Construct the four slots from geometry alone.
    fn baseline(y: f32, signed: bool) -> Line {
        let mut row = Line {
            pieces: Vec::new(),
            glyphs: Vec::new(),
            values: Vec::new(),
            rules: Vec::new(),
            baseline: y,
            em: 14.,
        };
        for x in [40., 130.] {
            for (dx, w, s) in [(0., 6., "-"), (38., 36., "64523")] {
                if !signed && s == "-" {
                    continue;
                }
                let start = row.glyphs.len();
                let bbox = Rect::new(x + dx, y - 10., w, if s == "-" { 2. } else { 10. });
                for ch in s.chars() {
                    row.glyphs.push(Glyph {
                        padded: false,
                        index: row.glyphs.len(),
                        bbox,
                        baseline: y,
                        em: 14.,
                        raw: ch,
                        digit: ch.is_ascii_digit().then_some(ch),
                    });
                    row.values.push(Some(ch));
                }
                row.pieces.push(Piece {
                    kind: if s == "-" {
                        Kind::Mark('-')
                    } else {
                        Kind::Body
                    },
                    start,
                    end: row.glyphs.len(),
                    bbox,
                    cap: 10.,
                });
            }
        }
        row.rules.resize(row.pieces.len() - 1, None);
        row
    }

    #[test]
    fn repeated_prefixes_require_real_distinct_rows_and_no_crossing_wall() {
        let mut row = baseline(100., true);
        let mut peers = [
            baseline(20., true),
            baseline(40., false),
            baseline(60., false),
        ];
        assert!(parallel(&row, &peers, 0));
        peers[2] = baseline(41., false);
        assert!(!parallel(&row, &peers, 0));
        peers[2] = baseline(60., false);
        row.rules[2] = Some((141., 142.));
        assert!(!parallel(&row, &peers, 0));
        row.rules[2] = None;
        row.pieces[2].bbox.x += 14.;
        assert!(!parallel(&row, &peers, 0));
    }

    #[test]
    fn a_dash_on_an_independent_endpoint_needs_two_joint_witnesses() {
        let mut row = baseline(80., false);
        row.pieces[0].kind = Kind::Mark('-');
        row.pieces[0].bbox = Rect::new(108., 74., 6., 2.);
        let mut peers = [baseline(20., false), baseline(40., false)];
        assert!(placeholder(&row, &peers, 0));
        peers[1].pieces[0].bbox.x -= 20.;
        assert!(!placeholder(&row, &peers, 0));
    }

    #[test]
    fn reversed_paint_order_alone_cannot_claim_a_sign() {
        fn single(y: f32, take_sign: bool) -> Line {
            let mut row = baseline(y, take_sign);
            row.pieces.truncate(if take_sign { 2 } else { 1 });
            row.rules.truncate(row.pieces.len() - 1);
            if take_sign {
                row.glyphs[0].index = 7;
            }
            row
        }
        let row = single(100., true);
        let mut peers = [single(30., true), single(50., false), single(70., false)];
        assert!(reversed_column(&row, &peers, 0));
        peers[0].glyphs[0].index = 0;
        assert!(!reversed_column(&row, &peers, 0));
    }

    #[test]
    fn explicit_padding_must_belong_to_the_isolated_mark() {
        assert!(isolated_padding("V  ", 'V'));
        assert!(isolated_padding("- ", '-'));
        for object in ["-", " - ", "- 45", "item - ", "4 - 5", "V ", "-\t"] {
            assert!(!isolated_padding(object, '-'));
        }
        fn sign_row(y: f32) -> Line {
            let mut r = baseline(y, true);
            r.glyphs[0].padded = true;
            for g in &mut r.glyphs[1..] {
                g.index += 1;
            }
            r
        }
        let mut row = sign_row(100.);
        let mut peers = [sign_row(20.), baseline(40., false), baseline(60., false)];
        assert!(padded_column(&row, &peers, 0));
        peers[0].glyphs[0].padded = false;
        assert!(!padded_column(&row, &peers, 0));
        peers[0].glyphs[0].padded = true;
        row.glyphs[2].index += 1;
        assert!(!padded_column(&row, &peers, 0));
        row.glyphs[2].index -= 1;
        row.rules[0] = Some((55., 56.));
        assert!(!padded_column(&row, &peers, 0));
    }

    #[test]
    fn earlier_text_interleaved_with_a_sign_cannot_license_unsigned_digits() {
        let mut row = baseline(100., true);
        row.pieces[1].kind = Kind::Other;
        row.pieces[2].kind = Kind::Body;
        row.glyphs[0].index = 5;
        for g in &mut row.glyphs[1..6] {
            g.index -= 1;
        }
        assert!(crossed(&row, 2));
        row.rules[1] = Some((118., 119.));
        assert!(!crossed(&row, 2));
        row.rules[1] = None;
        row.glyphs[0].index = 0;
        assert!(!crossed(&row, 2));
    }
}
