//! Locate a separate horizontal mark before a numeric reading. This
//! supplies a reason to inspect the crop, never a character or value.

/// A blank column must separate the first mark from taller ink. Require
/// its center to lie in the middle half of the remaining ink's height.
pub(super) fn leading(width: u32, height: u32, dark: impl Fn(u32, u32) -> bool) -> bool {
    let mut run = 0;
    let mut gap = false;
    let mut top = height;
    let mut bottom = 0;
    let mut high = height;
    let mut low = 0;
    for x in 0..width {
        let mut ys = (0..height).filter(|&y| dark(x, y));
        let Some(first) = ys.next() else {
            gap |= run != 0;
            continue;
        };
        let end = ys.next_back().unwrap_or(first) + 1;
        if gap {
            high = high.min(first);
            low = low.max(end);
        } else {
            run += 1;
            top = top.min(first);
            bottom = bottom.max(end);
        }
    }
    if low <= high || top < high || bottom > low {
        return false;
    }
    // Only bounded review crops reach this calculation.
    let bar = bottom - top;
    let body = low - high;
    let center = 2 * ((top - high) + (bottom - high));
    run >= 2 * bar && body >= 3 * bar && (body..=3 * body).contains(&center)
}
