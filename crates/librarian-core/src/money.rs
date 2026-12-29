//! A printed price with an explicit trailing currency sign. This is a
//! separate grammar from the ledger reader's leading sign and comma groups.

/// Require a full reading in hundredths. Never guess whether the last
/// separator of a three-digit group is a decimal point.
pub(crate) fn price(text: &str) -> Option<(i128, char)> {
    let text = text.trim();
    if text.len() > 40 {
        return None;
    }
    let symbol = text.chars().next_back()?;
    if !matches!(symbol, '€' | '£' | '$') {
        return None;
    }
    let s = text.strip_suffix(symbol)?.trim_end();
    let (whole, cents) = s.split_once([',', '.'])?;
    if cents.len() != 2 || !cents.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let grouping = [' ', '\u{00a0}', '\u{202f}'];
    let mut digits = 0;
    let mut value = 0i128;
    for (i, group) in whole.split(grouping).enumerate() {
        if group.is_empty()
            || (i == 0 && whole.contains(grouping) && group.len() > 3)
            || (i > 0 && group.len() != 3)
        {
            return None;
        }
        for b in group.bytes() {
            digits += 1;
            if !b.is_ascii_digit() || digits > 24 {
                return None;
            }
            value = value * 10 + i128::from(b - b'0');
        }
    }
    Some((value * 100 + cents.parse::<i128>().ok()?, symbol))
}
