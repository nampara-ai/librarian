//! Review the printed spelling of a number. Separators and signs must have
//! their own visible ink. Never infer a locale, scale, debit or missing mate.
use super::*;
#[path = "cells.rs"]
mod cells;

#[derive(Serialize)]
pub struct AmountAudit {
    pages: Vec<Page>,
    findings: Vec<Amount>,
}

#[derive(Default, Serialize)]
struct Page {
    page: u32,
    glyphs: usize,
    candidate_runs: usize,
    readable_runs: usize,
    withheld_boundaries: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    disputed_signs: Vec<Dispute>,
    flagged: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    unchanged: Option<Vec<Amount>>,
    skipped: Option<&'static str>,
}

#[derive(Serialize)]
struct Dispute {
    sign_index: usize,
    body_index: usize,
    rule: &'static str,
    reason: &'static str,
    witness_index: Option<usize>,
}

#[derive(Serialize)]
struct Amount {
    page: u32,
    bbox: Rect,
    original: String,
    proposed: String,
    changes: Vec<Change>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cell: Option<cells::Evidence>,
}

#[derive(Serialize)]
struct Change {
    index: usize,
    bbox: Rect,
    original: char,
    proposed: char,
}

struct Glyph {
    // Explicit source space immediately following this glyph.
    padded: bool,
    // Inclusive source index at the end of an isolated mark and value.
    object_end: Option<usize>,
    index: usize,
    bbox: Rect,
    baseline: f32,
    em: f32,
    raw: char,
    digit: Option<char>,
}

fn isolated_padding(object: &str, raw: char) -> bool {
    object
        .strip_prefix(raw)
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b == b' '))
}

impl Glyph {
    fn currency(&self) -> bool {
        matches!(self.raw, '$' | '£' | '€' | '¥') && self.digit.is_none()
    }

    // A separate currency token often follows a real space. Keep it outside
    // the value even when its tight box almost touches the last digit.
    fn separate_unit(&self, right: &Self) -> bool {
        (self.currency() || right.currency())
            && right.index > self.index + 1
            && right.bbox.x > self.bbox.right()
    }

    fn adjacent(&self, right: &Self) -> bool {
        let em = self.em.max(right.em);
        let gap = right.bbox.x - self.bbox.right();
        (self.baseline - right.baseline).abs() <= 0.13 * em
            && self.em.min(right.em) >= 0.65 * em
            // Slanted serifs can overlap without reversing the glyph order.
            && gap >= -0.5 * self.bbox.w.min(right.bbox.w)
            && gap <= 0.43 * em
            && !self.separate_unit(right)
            && right.bbox.cx() > self.bbox.cx()
    }
}

// Small normalized bitmap of the glyph's own ink. Use the baseline of
// the surrounding digits to distinguish a period from a descending comma.
struct Ink {
    pixels: [[bool; 12]; 16],
}

impl Ink {
    fn read(image: &Raster, b: Rect) -> Option<Self> {
        let (x, y) = (b.x * image.sx, b.y * image.sy);
        let (w, h) = (b.w * image.sx, b.h * image.sy);
        if w < 1.5 || h < 1.5 || w > 180. || h > 180. {
            return None;
        }
        let mut values = [[0u8; 12]; 16];
        let mut dark = 255;
        // Dark on light. Reference the surrounding paper for solid strokes.
        let mut light = 0;
        for (j, row) in values.iter_mut().enumerate() {
            let py = (y + (j as f32 + 0.5) * h / 16.) as usize;
            if py >= image.height {
                return None;
            }
            let line = &image.pixels[py * image.stride..][..image.width];
            for (i, val) in row.iter_mut().enumerate() {
                *val = *line.get((x + (i as f32 + 0.5) * w / 12.) as usize)?;
                dark = dark.min(*val);
                light = light.max(*val);
            }
            for px in [(x as usize).saturating_sub(2), (x + w).ceil() as usize + 1] {
                if let Some(&v) = line.get(px) {
                    light = light.max(v);
                }
            }
        }
        if light < 155 || light - dark < 80 {
            return None;
        }
        let mid = dark + (light - dark) / 2;
        let pixels = values.map(|r| r.map(|v| v < mid));
        Some(Self { pixels })
    }

    fn bend(&self) -> Option<f32> {
        let center = |start: usize| {
            let mut n = 0;
            let mut x = 0;
            for row in &self.pixels[start..start + 4] {
                for (i, &ink) in row.iter().enumerate() {
                    if ink {
                        n += 1;
                        x += i;
                    }
                }
            }
            (n >= 3).then(|| x as f32 / n as f32)
        };
        let high = center(0)?;
        let low = center(12)?;
        let middle = center(6)?;
        if (high - low).abs() > 9. {
            return None;
        }
        Some((high + low) * 0.5 - middle)
    }

    fn cross(&self) -> bool {
        let band = |top: usize, left: usize| {
            self.pixels[top..top + 4]
                .iter()
                .map(|row| row[left..left + 4].iter().filter(|&&b| b).count())
                .sum::<usize>()
        };
        [(0, 4), (12, 4), (6, 0), (6, 8), (6, 4)]
            .iter()
            .all(|&(y, x)| band(y, x) >= 5)
            && [(0, 0), (0, 8), (12, 0), (12, 8)]
                .iter()
                .all(|&(y, x)| band(y, x) <= 3)
    }

    fn mark(&self, b: Rect, base: f32, cap: f32) -> Option<char> {
        let h = b.h / cap;
        let w = b.w / cap;
        let below = (b.bottom() - base) / cap;
        let mid = (base - b.cy()) / cap;
        let aspect = w / h;
        let count = self.pixels.iter().flatten().filter(|&&p| p).count();
        if count < 18 {
            return None;
        }
        if h <= 0.55 && w <= 0.56 && (-0.06..=0.34).contains(&below) {
            if below >= 0.075 && h >= 0.20 && aspect <= 1.22 {
                return Some(',');
            }
            if below.abs() <= 0.055 && h <= 0.31 && (0.58..=1.65).contains(&aspect) && count >= 61 {
                return Some('.');
            }
        }
        if (0.19..=0.76).contains(&mid) {
            if aspect >= 1.75 && (0.18..=1.58).contains(&w) && h < 0.30 && count >= 87 {
                return Some('-');
            }
            if (0.40..=1.3).contains(&h) && (0.65..=1.5).contains(&aspect) && self.cross() {
                return Some('+');
            }
        }
        if (0.97..=1.85).contains(&h)
            && (0.08..=0.60).contains(&below)
            && (0.12..=0.56).contains(&aspect)
        {
            let bend = self.bend()?;
            if bend.abs() >= 1.7 {
                return Some(if bend > 0. { '(' } else { ')' });
            }
        }
        None
    }
}

fn standard(c: char) -> char {
    match c {
        '−' | '﹣' | '－' => '-',
        _ => c,
    }
}

// Test spelling only. A single separator such as 1,000 is intentionally
// left as printed, with no inferred decimal exponent.
fn spelling(text: &str) -> bool {
    let prefix = text.strip_prefix(['$', '£', '€', '¥']);
    let text = prefix.unwrap_or(text);
    let mut body = text;
    if let Some(inner) = text.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        body = inner;
    } else if let Some(inner) = text
        .strip_prefix(['-', '+'])
        .or_else(|| text.strip_suffix(['-', '+']))
    {
        body = inner;
    }
    if prefix.is_none() {
        body = body.strip_prefix(['$', '£', '€', '¥']).unwrap_or(body);
    }
    let mut groups = body.split(['.', ',']);
    let first = groups.next().unwrap_or("");
    if first.is_empty() || !first.bytes().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let mut separators = body.bytes().filter(|b| matches!(b, b'.' | b',')).peekable();
    let mut grouping = None;
    for g in groups {
        if g.is_empty() || !g.bytes().all(|c| c.is_ascii_digit()) {
            return false;
        }
        let sep = separators.next().unwrap();
        if separators.peek().is_some() {
            if first.len() > 3 || g.len() != 3 || grouping.is_some_and(|prev| prev != sep) {
                return false;
            }
            grouping = Some(sep);
        } else if grouping == Some(sep) && g.len() != 3 {
            return false;
        }
    }
    true
}

// PDF text extraction may omit a painted sign entirely (e.g. a leading
// space mapping). Check the paper itself for nearby unaccounted strokes,
// including gaps inside a run. Ignore one raster pixel at the edges for
// antialiasing. A rule or a close column may cause a conservative refusal.
fn occupied(image: &Raster, left: f32, right: f32, base: f32, cap: f32) -> bool {
    let x0 = ((left * image.sx).ceil() as usize).saturating_add(1);
    let x1 = ((right * image.sx) as usize)
        .min(image.width)
        .saturating_sub(1);
    if x1 <= x0 {
        return false;
    }
    let y0 = ((base - cap) * image.sy) as usize;
    let y1 = (((base + cap * 0.22) * image.sy).ceil() as usize).min(image.height);
    // Use local contrast down each column. Uniform shaded paper and
    // vertical rules through the entire band contribute no strokes.
    let mut dark = 0;
    for x in x0..x1 {
        let sample = |y: usize| image.pixels[y * image.stride + x];
        let light = (y0..y1).map(sample).max().unwrap_or(0);
        if light < 155 {
            continue;
        }
        dark += (y0..y1).filter(|&y| sample(y) < light - 70).count();
        if dark >= 3 {
            return true;
        }
    }
    false
}

// A sign in its own column can belong to a different record. Suppress the
// proposal if either next glyph on the same line looks like an isolated sign.
// The raw character may itself be mapped to a space, digit or arbitrary letter.
fn detached(g: &Glyph, image: &Raster, base: f32, cap: f32, leading: bool) -> bool {
    if (g.baseline - base).abs() > 0.25 * cap || g.currency() {
        return false;
    }
    let r = g.bbox;
    let mark = Ink::read(image, r).and_then(|ink| ink.mark(r, base, cap));
    // A closing arc on the left belongs with earlier text. Likewise an
    // opening arc on the right. Raw text cannot override a visible arc.
    if let Some(c @ ('(' | ')')) = mark {
        return leading == (c == '(');
    }
    matches!(mark, Some('-' | '+'))
        || matches!(standard(g.raw), '-' | '+' | '(' | ')')
        || (r.w >= 1.5 * r.h && r.cy() < base && r.cy() > base - cap)
}

fn read_glyph(g: &Glyph, image: &Raster, base: f32, cap: f32) -> Option<char> {
    let b = g.bbox;
    let ink = Ink::read(image, b)?;
    Some(if let Some(mark) = ink.mark(b, base, cap) {
        mark
    } else if g.currency() && b.h > 0.75 * cap {
        g.raw
    } else if (0.68..=1.23).contains(&(b.h / cap))
        && (b.bottom() - base).abs() < 0.16 * cap
        && (0.105..=1.14).contains(&(b.w / cap))
    {
        g.digit?
    } else {
        return None;
    })
}

fn check(
    run: &[Glyph],
    before: Option<&Glyph>,
    after: Option<&Glyph>,
    image: &Raster,
    status: &mut Page,
) -> Option<Amount> {
    if !(1..=48).contains(&run.len()) || !run.iter().any(|g| g.digit.is_some()) {
        return None;
    }
    if run.len() == 1 && run[0].raw.is_ascii_digit() {
        return None;
    }
    status.candidate_runs += 1;
    let mut heights: Vec<f32> = run
        .iter()
        .filter(|g| g.digit.is_some() && g.bbox.h >= g.em * 0.42)
        .map(|g| g.bbox.h)
        .collect();
    if heights.is_empty() {
        return None;
    }
    heights.sort_by(f32::total_cmp);
    let cap = heights[heights.len() / 2];
    if cap * image.sy < 10. {
        return None;
    }
    let base = run
        .iter()
        .find(|g| g.digit.is_some() && g.bbox.h == cap)?
        .baseline;
    let mut original = String::new();
    let mut proposed = String::new();
    let mut changes = Vec::new();
    let mut bbox = run[0].bbox;
    for g in run {
        let b = g.bbox;
        let value = read_glyph(g, image, base, cap)?;
        bbox = bbox.union(&b);
        original.push(g.raw);
        proposed.push(value);
        if value != standard(g.raw) {
            changes.push(Change {
                index: g.index,
                bbox: b,
                original: g.raw,
                proposed: value,
            });
        }
    }
    if !spelling(&proposed) {
        return None;
    }
    // Look across the white space to the next token, including places
    // where PDFium omitted a glyph. Bound empty margins to a short field.
    let aligned = |g: &&Glyph| (g.baseline - base).abs() <= 0.25 * cap;
    let prev = before.filter(aligned).filter(|g| g.bbox.right() < bbox.x);
    let next = after.filter(aligned).filter(|g| g.bbox.x > bbox.right());
    let field = bbox.w.clamp(4. * cap, 12. * cap);
    let mut left = bbox.x - field;
    let mut right = bbox.right() + field;
    if let Some(g) = prev {
        left = left.max(g.bbox.right());
    }
    if let Some(g) = next {
        right = right.min(g.bbox.x);
    }
    let loose_sign = prev.is_some_and(|g| detached(g, image, base, cap, true))
        || next.is_some_and(|g| detached(g, image, base, cap, false));
    let ink = |a, b| occupied(image, a, b, base, cap);
    if loose_sign
        || ink(left, bbox.x)
        || ink(bbox.right(), right)
        || run
            .windows(2)
            .any(|pair| ink(pair[0].bbox.right(), pair[1].bbox.x))
    {
        status.withheld_boundaries += 1;
        return None;
    }
    status.readable_runs += 1;
    if changes.is_empty() {
        return None;
    }
    Some(Amount {
        page: status.page,
        bbox,
        original,
        proposed,
        changes,
        cell: None,
    })
}

fn inspect_page(
    page: &PdfPage<'_>,
    mode: DigitMode,
    specimens: Option<&Specimens>,
    status: &mut Page,
) -> Result<Vec<Amount>> {
    let (width, height, display) = page_geometry(page);
    if !display.upright {
        status.skipped = Some("page_rotation");
        return Ok(Vec::new());
    }
    let text = page.text()?;
    let chars = text.chars();
    if chars.len() > 150_000 {
        status.skipped = Some("text_limit");
        return Ok(Vec::new());
    }
    let mut supported = BTreeMap::new();
    let mut suspect = std::collections::BTreeSet::new();
    let mut unresolved = std::collections::BTreeSet::new();
    let cells = status.unchanged.is_some();
    if let Some(specimens) = specimens {
        let mut info = Coverage {
            page: status.page,
            ..Default::default()
        };
        let findings = inspect(page, specimens, &mut info, mode, cells)?;
        if mode != DigitMode::Native {
            for f in &findings {
                supported.insert(f.index, f.proposed);
            }
        }
        // A newly visible sign must not make an otherwise dubious digit
        // trustworthy. Require reciprocal, independently repeated ink
        // disagreements within one font before proposing a transposition.
        if status.unchanged.is_some() && info.skipped.is_none() {
            let mut native = Coverage {
                page: status.page,
                ..Default::default()
            };
            let swaps = if mode == DigitMode::Shifted {
                inspect(page, specimens, &mut native, DigitMode::Native, true)?
            } else {
                findings
            };
            let mut pairs = BTreeMap::<_, Vec<_>>::new();
            for f in swaps {
                if f.original.is_ascii_digit()
                    && let Ok(c) = chars.get(f.index)
                {
                    pairs
                        .entry((c.font_name(), f.original, f.proposed))
                        .or_default()
                        .push(f.index);
                }
            }
            for ((font, from, to), indices) in &pairs {
                suspect.insert((font.clone(), *from));
                suspect.insert((font.clone(), *to));
                if pairs.contains_key(&(font.clone(), *to, *from)) {
                    for &i in indices {
                        supported.entry(i).or_insert(*to);
                    }
                }
            }
        }
        if info.skipped.is_some() {
            status.skipped = info.skipped;
            return Ok(Vec::new());
        }
    }
    let mut glyphs: Vec<Glyph> = Vec::new();
    // PDFium may reload the text page when reading an individual object.
    // Bound this optional probe even on a pathological page.
    let mut probes = 0;
    let mut stream = chars.iter().peekable();
    while let Some(c) = stream.next() {
        if !matches!(c.is_generated(), Ok(false))
            || unpainted(&c)
            || !c.angle_degrees().is_ok_and(|a| horizontal_text(a, cells))
        {
            continue;
        }
        if cells
            && probes < 64
            && let Some(prev) = glyphs.last_mut()
            && prev.bbox.w >= 1.75 * prev.bbox.h
            && c.unicode_char() == Some(' ')
            && prev.index + 1 == c.index()
            // Labels and adjacent placeholders must not spend the probe budget.
            && stream.peek().is_some_and(|d| {
                d.index() == c.index()+1 && (d.unicode_char().is_some_and(|v| v.is_ascii_digit())
                    || supported.contains_key(&d.index()))
            })
        {
            probes += 1;
            if let Ok(t) = c.text_object() {
                let value = t.text();
                prev.padded = isolated_padding(&value, prev.raw);
                // A single PDF object can also contain the complete signed
                // field. Check actual source membership before trusting it.
                if !prev.padded
                    && let Some(tail) = value
                        .strip_prefix(prev.raw)
                        .and_then(|s| s.strip_prefix(' '))
                    && !tail.trim_end_matches(' ').is_empty()
                    && !tail.trim_end_matches(' ').contains(char::is_whitespace)
                    && let Ok(members) = text.chars_for_object(&t)
                    && members.first_char_index() == Some(prev.index)
                    && let Some(last) = members.last_char_index()
                    && last + 1 - prev.index == members.len()
                    && value.chars().count() == members.len()
                {
                    prev.object_end = Some(last - (tail.len() - tail.trim_end_matches(' ').len()));
                }
            }
        }
        let (Ok(b), Ok((ox, oy))) = (c.tight_bounds(), c.origin()) else {
            continue;
        };
        let (x, y) = display.point(b.left().value, b.top().value);
        let bbox = Rect::from_edges(x, y, x + b.width().value, y + b.height().value);
        if !bbox.finite()
            || bbox.w < 0.1
            || bbox.h < 0.1
            || x < 0.
            || y < 0.
            || bbox.right() > width
            || bbox.bottom() > height
        {
            continue;
        }
        let baseline = display.point(ox.value, oy.value).1;
        let em = c.matrix().map_or_else(
            |_| c.scaled_font_size().value.abs(),
            |m| c.unscaled_font_size().value.abs() * m.c().hypot(m.d()),
        );
        if !baseline.is_finite() || !em.is_finite() || em <= 0. {
            continue;
        }
        let raw = c.unicode_char().unwrap_or(char::REPLACEMENT_CHARACTER);
        let index = c.index();
        // Retain suspect digits during segmentation. Withholding them
        // earlier could split a single amount into two plausible fragments.
        if raw.is_ascii_digit()
            && !suspect.is_empty()
            && !supported.contains_key(&index)
            && suspect.contains(&(c.font_name(), raw))
        {
            unresolved.insert(index);
        }
        let digit = supported
            .get(&index)
            .copied()
            .or_else(|| raw.is_ascii_digit().then_some(raw));
        glyphs.push(Glyph {
            padded: false,
            object_end: None,
            index,
            bbox,
            baseline,
            em,
            raw,
            digit,
        });
    }
    status.glyphs = glyphs.len();
    if !glyphs.iter().any(|g| g.digit.is_some()) {
        return Ok(Vec::new());
    }
    let image = Raster::render(page, width, height)?;
    if status.unchanged.is_some() {
        return Ok(cells::read(glyphs, &image, status, &unresolved));
    }
    let mut flags = Vec::new();
    let mut start = 0usize;
    for run in glyphs.chunk_by(Glyph::adjacent) {
        let before = start.checked_sub(1).and_then(|i| glyphs.get(i));
        start += run.len();
        let after = glyphs.get(start);
        if let Some(a) = check(run, before, after, &image, status) {
            flags.push(a);
        }
    }
    Ok(flags)
}

pub fn audit(
    pdfium: &Pdfium,
    path: &Path,
    page: Option<u32>,
    mode: DigitMode,
) -> Result<AmountAudit> {
    run(pdfium, path, page, mode, false)
}

/// Review signed spellings with ownership evidence, including unchanged readings.
pub fn audit_cells(
    pdfium: &Pdfium,
    path: &Path,
    page: Option<u32>,
    mode: DigitMode,
) -> Result<AmountAudit> {
    run(pdfium, path, page, mode, true)
}

fn run(
    pdfium: &Pdfium,
    path: &Path,
    page: Option<u32>,
    mode: DigitMode,
    with_cells: bool,
) -> Result<AmountAudit> {
    let pdf = pdfium
        .load_pdf_from_file(path, None)
        .context("Cannot open PDF for amount audit")?;
    let count = pdf.pages().len() as u32;
    ensure!(
        count > 0 && page.is_none_or(|n| n >= 1 && n <= count),
        "Select a page from 1 to {count}"
    );
    let specimens = (with_cells || mode != DigitMode::Native)
        .then(|| Specimens::new(pdfium))
        .transpose()?;
    let mut out = AmountAudit {
        pages: Vec::new(),
        findings: Vec::new(),
    };
    let mut edits = 0;
    for n in page.unwrap_or(1)..=page.unwrap_or(count) {
        let mut status = Page {
            page: n,
            unchanged: with_cells.then(Vec::new),
            ..Default::default()
        };
        let p = pdf.pages().get((n - 1) as i32)?;
        let hits = inspect_page(&p, mode, specimens.as_ref(), &mut status)
            .with_context(|| format!("Cannot check amount marks on page {n}"))?;
        status.flagged = hits.len();
        edits += hits
            .iter()
            .chain(status.unchanged.iter().flatten())
            .map(|h| h.cell.as_ref().map_or(h.changes.len(), |e| e.indices.len()))
            .sum::<usize>();
        ensure!(
            edits <= MAX_FINDINGS,
            "Too many audit characters. Select one page at a time."
        );
        out.pages.push(status);
        out.findings.extend(hits);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punctuation_is_retained_and_unpaired_signs_are_rejected() {
        for s in [
            "(1,234.50)",
            "-1.234,50",
            "1,000",
            "345-",
            "1.234.567",
            "0.50",
            "($38.41)",
            "+1,325",
        ] {
            assert!(spelling(s), "{s}");
        }
        for s in [
            "(12", "12)", "(0.00)-", "-0+", "1.2.3", "123,", "4--7", "12..03", "( )", "$$5", "-",
            "2025-09",
        ] {
            assert!(!spelling(s), "{s}");
        }
    }

    #[test]
    fn require_visible_strokes_and_use_the_digits_baseline() {
        let white = Raster {
            width: 20,
            height: 20,
            stride: 20,
            pixels: vec![255; 400],
            sx: 1.,
            sy: 1.,
        };
        assert!(Ink::read(&white, Rect::new(0., 0., 3., 4.)).is_none());
        let ink = Ink {
            pixels: [[true; 12]; 16],
        };
        let mark = |y, w, h| ink.mark(Rect::new(1., y, w, h), 10., 10.);
        assert_eq!(mark(8., 2., 2.), Some('.'));
        assert_eq!(mark(8., 2., 4.), Some(','));
        assert_eq!(mark(4., 6., 1.), Some('-'));
        assert_eq!(mark(7., 2., 2.), None);
        assert_eq!(mark(1., 2., 11.), None);
        let cross = Ink {
            pixels: std::array::from_fn(|y| {
                std::array::from_fn(|x| (4..8).contains(&x) || (6..10).contains(&y))
            }),
        };
        assert_eq!(cross.mark(Rect::new(1., 1., 8., 8.), 10., 10.), Some('+'));
    }

    #[test]
    fn refuse_unrepresented_ink_even_when_the_source_has_no_sign_character() {
        let mut image = Raster {
            width: 48,
            height: 24,
            stride: 48,
            pixels: vec![255; 48 * 24],
            sx: 1.,
            sy: 1.,
        };
        assert!(!occupied(&image, -4., 14., 20., 16.));
        image.pixels.fill(165);
        for row in image.pixels.chunks_mut(48) {
            row[3] = 0;
        }
        assert!(!occupied(&image, -4., 14., 20., 16.));
        image.pixels[12 * 48 + 6..12 * 48 + 12].fill(10);
        assert!(occupied(&image, -4., 14., 20., 16.));
        assert!(!occupied(&image, 14., 33., 20., 16.));
        assert!(!occupied(&image, 40., 32., 20., 16.));
        assert!(!occupied(&image, 40., 70., 20., 16.));
    }

    #[test]
    fn italic_overlap_is_contiguous_and_spaced_currency_is_separate() {
        let glyph = |index, x, raw: char| Glyph {
            padded: false,
            object_end: None,
            index,
            raw,
            em: 12.,
            baseline: 20.,
            bbox: Rect::new(x, 11., 6., 9.),
            digit: raw.is_ascii_digit().then_some(raw),
        };
        let first = glyph(1, 10., '7');
        assert!(first.adjacent(&glyph(2, 14., '1')));
        assert!(!first.adjacent(&glyph(2, 10., '1')));
        assert!(first.adjacent(&glyph(2, 18., '0')));
        assert!(!first.adjacent(&glyph(3, 18., '£')));
        assert!(!first.adjacent(&glyph(3, 40., '0')));
    }

    #[test]
    fn withhold_for_a_separate_minus_on_the_same_line() {
        let image = Raster {
            width: 64,
            height: 32,
            stride: 64,
            pixels: vec![255; 64 * 32],
            sx: 1.,
            sy: 1.,
        };
        let mut g = Glyph {
            padded: false,
            object_end: None,
            index: 0,
            bbox: Rect::new(2., 14., 6., 1.),
            raw: 'Q',
            em: 14.,
            baseline: 20.,
            digit: None,
        };
        assert!(detached(&g, &image, 20., 10., true));
        assert!(!detached(&g, &image, 10., 10., true));
        g.bbox = Rect::new(2., 10., 6., 10.);
        g.raw = '3';
        assert!(!detached(&g, &image, 20., 10., true));
    }

    #[test]
    fn opening_and_closing_arcs_have_opposite_bends() {
        for (flip, expected) in [(false, '('), (true, ')')] {
            let ink = Ink {
                pixels: std::array::from_fn(|y| {
                    std::array::from_fn(|x| {
                        let x = if flip { 11 - x } else { x };
                        x.abs_diff((y.abs_diff(8) * y.abs_diff(8)) / 7 + 1) <= 1
                    })
                }),
            };
            assert_eq!(
                ink.mark(Rect::new(0., 0., 3., 12.), 10., 10.),
                Some(expected)
            );
        }
    }
}
