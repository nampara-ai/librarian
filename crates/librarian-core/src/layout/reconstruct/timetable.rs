//! A schedule can start immediately with a record, or follow one or
//! more tiers of labels. Never project the first departure into the
//! column names when it continues the pattern of the records below.
use super::Element;

#[derive(Clone, Copy)]
struct Time {
    minutes: u16,
    colon: bool,
    marked: bool,
}

impl Time {
    fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        // A compact number alone is not evidence of a time. Such numbers
        // are usable only beneath a column marked as a time.
        let suffix = ["a", "p", "am", "pm", "a.m.", "p.m."]
            .into_iter()
            .find_map(|s| text.strip_suffix(s));
        let value = suffix.unwrap_or(text).trim_end();
        let (hour, minute, colon) = if let Some((h, m)) = value.split_once(':') {
            (h, m, true)
        } else {
            let (h, m) = value.split_at_checked(value.len().checked_sub(2)?)?;
            (h, m, false)
        };
        if !(1..=2).contains(&hour.len())
            || minute.len() != 2
            || !hour
                .bytes()
                .chain(minute.bytes())
                .all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let h = hour.parse::<u16>().ok()?;
        let m = minute.parse::<u16>().ok()?;
        if m >= 60 || h >= 24 || (suffix.is_some() && !(1..=12).contains(&h)) {
            return None;
        }
        Some(Self {
            minutes: h * 60 + m,
            colon,
            marked: suffix.is_some(),
        })
    }
}

// Four consecutive records in fixed columns. Require progression both
// across the schedule and down each column, with similar spacing between
// the columns. Preserve time axes above plain measurements.
fn run(rows: &[[Option<Time>; 4]]) -> bool {
    let mut prior: Option<[u16; 4]> = None;
    let mut tracks = 0;
    for column in rows {
        let [Some(a), Some(b), Some(c), Some(d)] = *column else {
            prior = None;
            tracks = 0;
            continue;
        };
        let values = [a, b, c, d];
        let times = values.map(|v| v.minutes);
        if (!a.colon && !a.marked)
            || values.iter().any(|v| v.colon != a.colon)
            || !times.windows(2).all(|p| p[1] > p[0] && p[1] - p[0] <= 120)
        {
            prior = None;
            tracks = 0;
            continue;
        }
        let connected = prior.is_some_and(|prev| {
            let gap = times[0].saturating_sub(prev[0]);
            (1..=60).contains(&gap)
                && (1..4).all(|i| times[i] > prev[i] && (times[i] - prev[i]).abs_diff(gap) <= 5)
        });
        tracks = if connected { tracks + 1 } else { 1 };
        if tracks >= 4 {
            return true;
        }
        prior = Some(times);
    }
    false
}

pub(super) fn restore(table: &mut Element) {
    if !(4..=256).contains(&table.cols) || table.rows < 4 {
        return;
    }
    let Some(row) = table.cells.iter().filter(|c| c.header).map(|c| c.row).max() else {
        return;
    };
    if row > table.rows - 4
        || table
            .cells
            .iter()
            .any(|c| c.header != (c.row <= row) || (c.row < row && c.rowspan > row - c.row))
    {
        return;
    }
    let mut columns = vec![[None; 4]; table.cols as usize];
    for cell in &table.cells {
        if !(row..row + 4).contains(&cell.row) {
            continue;
        }
        if cell.row == row && (cell.rowspan != 1 || cell.colspan != 1) && !cell.text.is_empty() {
            return;
        }
        if cell.rowspan == 1 && cell.colspan == 1 {
            let Some(track) = columns.get_mut(cell.col as usize) else {
                return;
            };
            track[(cell.row - row) as usize] = Time::read(&cell.text);
        }
    }
    let required = columns.len() * 2;
    let colon = columns
        .iter()
        .filter(|c| c[0].is_some_and(|v| v.colon))
        .count()
        * 3
        >= required;
    let compact = columns
        .iter()
        .filter(|c| c[0].is_some_and(|v| !v.colon && v.marked))
        .count()
        * 3
        >= required;
    if (!colon && !compact) || !run(&columns) {
        return;
    }
    for cell in &mut table.cells {
        if cell.row == row {
            cell.header = false;
        }
    }
}
