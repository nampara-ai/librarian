use super::*;
use ego_tree::NodeId;

#[derive(Default)]
pub(super) struct Fragments {
    targets: BTreeMap<String, Result<String, &'static str>>,
    anchors: BTreeMap<NodeId, String>,
}

fn decode(fragment: &str) -> String {
    let mut bytes = Vec::with_capacity(fragment.len());
    let mut rest = fragment.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'%'
            && let [a, b, more @ ..] = tail
            && let (Some(hi), Some(lo)) = ((*a as char).to_digit(16), (*b as char).to_digit(16))
        {
            bytes.push((hi * 16 + lo) as u8);
            rest = more;
        } else {
            bytes.push(byte);
            rest = tail;
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| fragment.to_owned())
}

impl Fragments {
    pub(super) fn collect(root: ElementRef<'_>) -> Self {
        let mut result = Self::default();
        for link in root.select(&Selector::parse("a[href]").unwrap()) {
            if let Some(key) = link.attr("href").and_then(|h| h.strip_prefix('#')) {
                result.targets.insert(decode(key), Err("missing"));
            }
        }
        if result.targets.is_empty() {
            return result;
        }
        let mut unique = BTreeMap::new();
        for e in root.descendants().filter_map(ElementRef::wrap) {
            let id = e.value().attr("id");
            let name = e.value().attr("name").filter(|_| e.value().name() == "a");
            for key in [id, name.filter(|n| Some(*n) != id)].into_iter().flatten() {
                if !key.is_empty() && result.targets.contains_key(key) {
                    unique
                        .entry(key)
                        .and_modify(|entry| *entry = None)
                        .or_insert(Some(e));
                }
            }
        }
        for (key, target) in unique {
            let value = match target {
                None => Err("ambiguous"),
                Some(e)
                    if omitted(e)
                        || e.ancestors().filter_map(ElementRef::wrap).any(|a| {
                            omitted(a)
                                || matches!(a.value().name(), "table" | "math" | "pre" | "code")
                        }) =>
                {
                    Err("not separately rendered")
                }
                Some(e) => {
                    let anchor = format!("lib-{}", blake3::hash(key.as_bytes()).to_hex());
                    result
                        .anchors
                        .entry(e.id())
                        .or_default()
                        .push_str(&format!("<a id=\"{anchor}\"></a>"));
                    Ok(anchor)
                }
            };
            result.targets.insert(key.to_owned(), value);
        }
        result
    }

    pub(super) fn anchor(&self, e: ElementRef<'_>) -> &str {
        self.anchors.get(&e.id()).map_or("", String::as_str)
    }

    pub(super) fn link(&self, key: &str, label: String, findings: &mut Vec<String>) -> String {
        match self.targets.get(&decode(key)) {
            Some(Ok(anchor)) => format!("[{label}](#{anchor})"),
            other => {
                let reason = other
                    .and_then(|v| v.as_ref().err())
                    .copied()
                    .unwrap_or("missing");
                let sample: String = key
                    .chars()
                    .take(100)
                    .flat_map(char::escape_default)
                    .collect();
                findings.push(format!("HTML fragment #{sample} is {reason}; link omitted"));
                label
            }
        }
    }
}
