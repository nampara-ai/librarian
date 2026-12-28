use std::collections::HashSet;
use std::sync::LazyLock;

pub(crate) type List = HashSet<&'static str>;
pub(crate) static COMMON: LazyLock<List> =
    LazyLock::new(|| include_str!("../data/6of12.txt").lines().collect());
pub(crate) static WIDE: LazyLock<List> =
    LazyLock::new(|| include_str!("../data/2of12.txt").lines().collect());

pub(crate) fn listed(s: &str) -> bool {
    COMMON.contains(s) || WIDE.contains(s)
}

/// Whether a word in small letters is English, also with an ending.
pub fn recognized(s: &str) -> bool {
    if !s.is_ascii() {
        return false;
    }
    if listed(s) {
        return true;
    }
    for suffix in ["s", "es", "ed", "ing", "er", "est", "ly", "ness"] {
        let Some(base) = s.strip_suffix(suffix).filter(|b| b.len() >= 3) else {
            continue;
        };
        if listed(base) {
            return true;
        }
        if let Some(stem) = base.strip_suffix('i')
            && listed(&format!("{stem}y"))
        {
            return true;
        }
        if matches!(suffix, "ed" | "ing" | "er" | "est") {
            let short = &base[..base.len() - 1];
            if (short.ends_with(&base[base.len() - 1..]) && listed(short))
                || listed(&format!("{base}e"))
            {
                return true;
            }
        }
    }
    false
}
