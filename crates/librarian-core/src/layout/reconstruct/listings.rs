//! A shaded log or object may be in a proportional font. Its text can
//! cross the bounding box of a background path that starts off the page.
use super::super::text::{Ctx, Join, Line, compose_indented, lines_from};
use super::{Element, Node, Origin, Rect, RegionKind, Role, element, union_all};

// An optional syslog priority belongs to the same example as the object.
fn priority(line: &str) -> bool {
    let Some((p, rest)) = line.strip_prefix('<').and_then(|s| s.split_once('>')) else {
        return false;
    };
    (1..=3).contains(&p.len())
        && p.bytes().all(|b| b.is_ascii_digit())
        && p.parse::<u8>().is_ok_and(|n| n <= 191)
        && !rest.trim().is_empty()
}

// Only recognize one member per printed line. Nesting has to agree
// with the left edges. Never balance a record continued on another page.
fn levels(lines: &[Line], text: &[String], em: f32) -> Option<Vec<u8>> {
    let start = usize::from(priority(text.first()?));
    if text.get(start)? != "{" {
        return None;
    }
    let mut indent = vec![0; start];
    let mut columns = vec![lines[start].bbox.x];
    let mut fields = 0;
    let mut pending = true;
    for (line, s) in lines.iter().zip(text).skip(start) {
        let x = line.bbox.x;
        if s == "}" || s == "}," {
            if pending {
                return None;
            }
            columns.pop()?;
        }
        if (x - columns.last()?).abs() > em * 0.4 {
            return None;
        }
        indent.push(((columns.len() - 1) * 4) as u8);
        if pending {
            if s != "{" || columns.len() >= 16 {
                return None;
            }
            let next = lines.get(indent.len())?.bbox.x;
            if next < x + 0.5 * em {
                return None;
            }
            columns.push(next);
            pending = false;
        } else if s != "}" && s != "}," {
            if columns.len() < 2 {
                return None;
            }
            let (key, _) = s.strip_prefix('"')?.split_once("\":")?;
            if key.is_empty() || key.contains('"') {
                return None;
            }
            fields += 1;
            pending = s.ends_with(':');
        }
    }
    (fields >= 4).then_some(indent)
}

fn framed(ctx: &Ctx, available: &[bool], rect: Rect) -> Option<Element> {
    let mut ids = Vec::new();
    for (i, w) in ctx.page.words.iter().enumerate() {
        if !rect.contains_center(&w.bbox) || w.excluded.is_some() {
            continue;
        }
        if !available[i]
            || w.hidden
            || w.origin != Origin::Native
            || w.rotated
            || !w.size.is_finite()
            || w.size < 1.0
            || w.text.chars().any(char::is_control)
            || rect.grow(1.0).intersection_area(&w.bbox) < 0.99 * w.bbox.area()
        {
            return None;
        }
        ids.push(i as u32);
    }
    if !(5..=4096).contains(&ids.len()) {
        return None;
    }
    let lines = lines_from(ctx, &ids);
    let em = lines.first()?.size;
    let step = lines.get(1)?.baseline - lines[0].baseline;
    if !(0.8 * em..=2.0 * em).contains(&step)
        || lines.iter().any(|l| (l.size - em).abs() > 0.05 * em)
        || lines
            .windows(2)
            .any(|p| (p[1].baseline - p[0].baseline - step).abs() > 0.15 * em)
    {
        return None;
    }
    let text: Vec<_> = lines.iter().map(|l| l.text(ctx)).collect();
    let indent = levels(&lines, &text, em)?;
    let rows: Vec<_> = lines.iter().collect();
    let composed = compose_indented(ctx, &rows, Join::Lines, &indent, false);
    // Composition must not fuse, repair or move a token in a displayed record.
    if !composed
        .text
        .lines()
        .map(str::trim_start)
        .eq(text.iter().map(String::as_str))
    {
        return None;
    }
    let bounds = union_all(lines.iter().map(|l| l.bbox));
    let mut code = element(ctx.page.number, Role::Code, bounds);
    code.text = composed.text;
    code.spans = composed.spans;
    code.font_size = em;
    code.words = lines.into_iter().flat_map(|l| l.words).collect();
    Some(code)
}

/// Fixed-form scientific programs use the first five columns for statement
/// labels and start statements in column seven. A scan may have no font
/// information. Require consistent physical columns as well as program syntax.
/// Leave every OCR character (including errors) and review decision intact.
fn fixed_form(ctx: &Ctx, available: &[bool]) -> Option<Element> {
    use super::super::geom::median;
    let words = &ctx.page.words;
    if !words
        .iter()
        .zip(available)
        .any(|(w, &ok)| ok && w.text == "SUBROUTINE")
    {
        return None;
    }
    let mut ids: Vec<_> = (0..words.len() as u32)
        .filter(|&i| available[i as usize])
        .collect();
    if !(16..=4096).contains(&ids.len())
        || ids.iter().any(|&i| {
            let w = ctx.word(i);
            w.rotated
                || w.excluded.is_some()
                || !w.bbox.finite()
                || w.text.chars().any(char::is_control)
        })
    {
        return None;
    }
    let coordinate = |i| ctx.word(i).bbox;
    let mut heights: Vec<_> = ids.iter().map(|&i| coordinate(i).h).collect();
    let height = median(&mut heights);
    let mut widths: Vec<_> = ids
        .iter()
        .filter_map(|&i| {
            let w = ctx.word(i);
            let chars = w.text.chars().count();
            (chars >= 5).then(|| w.bbox.w / chars as f32)
        })
        .collect();
    let mut starts: Vec<_> = ids
        .iter()
        .filter_map(|&i| {
            let w = ctx.word(i);
            matches!(w.text.as_str(), "RETURN" | "END").then_some(w.bbox.x)
        })
        .collect();
    if widths.len() < 8 || starts.len() < 2 || height < 1.0 {
        return None;
    }
    let pitch = median(&mut widths);
    let statement = median(&mut starts);
    if !(0.4..=1.2).contains(&(pitch / height)) {
        return None;
    }
    let column = |i| (coordinate(i).x - statement) / pitch;
    ids.sort_by(|&i, &j| coordinate(i).cy().total_cmp(&coordinate(j).cy()));
    let mut rows: Vec<Vec<u32>> = Vec::new();
    for i in ids {
        if let Some(row) = rows.last_mut()
            && coordinate(i).cy() - coordinate(row[0]).cy() <= 0.55 * height
        {
            row.push(i);
        } else {
            rows.push(vec![i]);
        }
    }
    for row in &mut rows {
        row.sort_by(|&i, &j| coordinate(i).x.total_cmp(&coordinate(j).x));
    }
    let aligned = |row: &[u32]| {
        let x = column(row[0]);
        (-7.0..=-5.0).contains(&x) || (-1.0..=6.0).contains(&x)
    };
    let start = rows.iter().position(|r| aligned(r))?;
    let end = rows.iter().rposition(|r| aligned(r))?;
    let lines = &rows[start..=end];
    if lines.len() < 12
        || lines.iter().any(|r| !aligned(r))
        || lines.windows(2).any(|pair| {
            !(0.55..=5.)
                .contains(&((coordinate(pair[1][0]).cy() - coordinate(pair[0][0]).cy()) / height))
        })
        || lines.iter().any(|row| {
            row.windows(2)
                .any(|p| coordinate(p[1]).x - coordinate(p[0]).right() > 12. * pitch)
        })
        || lines
            .iter()
            .filter(|r| column(r[0]) < -4. && ctx.word(r[0]).text.starts_with('C'))
            .count()
            < 2
        || !lines
            .iter()
            .any(|r| column(r[0]).abs() < 1. && ctx.word(r[0]).text == "SUBROUTINE")
        || !lines.iter().flatten().any(|&i| {
            ctx.word(i).text.starts_with("COMMON/") || ctx.word(i).text.starts_with("FORMAT(")
        })
    {
        return None;
    }
    let bounds = union_all(lines.iter().flatten().map(|&i| coordinate(i)));
    let mut code = element(ctx.page.number, Role::Code, bounds);
    code.font_size = height;
    for row in lines {
        if !code.text.is_empty() {
            code.text.push('\n');
        }
        let mut at = 0;
        for (index, &i) in row.iter().enumerate() {
            let target = if column(i) < -4. {
                0
            } else {
                6 + column(i).round().max(0.) as usize
            };
            let pad = if index == 0 {
                target
            } else if index == 1 && column(row[0]) < -4. && column(i).abs() < 1. {
                6usize.saturating_sub(at).max(1)
            } else {
                1
            };
            code.text.extend(std::iter::repeat_n(' ', pad));
            code.text.push_str(&ctx.word(i).text);
            code.words.push(i);
            at += pad + ctx.word(i).text.chars().count();
        }
    }
    Some(code)
}

pub(super) fn take(ctx: &Ctx, available: &mut [bool], atoms: &mut Vec<Node>) {
    if let Some(code) = fixed_form(ctx, available) {
        for &id in &code.words {
            available[id as usize] = false;
        }
        atoms.push(Node::Code(Box::new(code)));
    }
    let page = ctx.page;
    if !page
        .words
        .iter()
        .any(|w| w.origin == Origin::Native && w.text == "{")
    {
        return;
    }
    // Bound work on pages made up of thousands of tiny painted rectangles.
    let codes = page
        .regions
        .iter()
        .flatten()
        .filter(|r| r.kind == RegionKind::Code)
        .map(|r| r.bbox);
    let boxes = codes
        .chain(page.fills.iter().copied())
        .filter(|r| r.finite() && r.h >= 10. && r.w >= 10.);
    for rect in boxes.take(32) {
        if let Some(code) = framed(ctx, available, rect) {
            for id in &code.words {
                available[*id as usize] = false;
            }
            atoms.push(Node::Code(Box::new(code)));
        }
    }
}
