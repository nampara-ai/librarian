use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

fn declared(data: &[u8]) -> Option<&'static Encoding> {
    let head: String = data
        .iter()
        .take(1 << 16)
        .map(|b| char::from(*b).to_ascii_lowercase())
        .collect();
    for mark in ["charset=", "encoding="] {
        for (at, _) in head.match_indices(mark) {
            let rest = head[at + mark.len()..].trim_start_matches(['"', '\'', ' ']);
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':')))
                .unwrap_or(rest.len());
            if let Some(found) = Encoding::for_label(&rest.as_bytes()[..end]) {
                return Some(found);
            }
        }
    }
    None
}

pub fn text(data: &[u8], label: Option<&str>) -> String {
    let bom = Encoding::for_bom(data).map(|(encoding, _)| encoding);
    let spaced = |from: usize| {
        let zeros = data
            .iter()
            .skip(from)
            .step_by(2)
            .take(200)
            .filter(|b| **b == 0)
            .count();
        zeros > 50.min(data.len() / 4)
    };
    let encoding = bom
        .or_else(|| spaced(1).then_some(UTF_16LE))
        .or_else(|| spaced(0).then_some(UTF_16BE))
        .or_else(|| std::str::from_utf8(data).is_ok().then_some(UTF_8))
        .or_else(|| label.and_then(|label| Encoding::for_label(label.trim().as_bytes())))
        .or_else(|| declared(data).filter(|found| *found != UTF_16LE && *found != UTF_16BE))
        .unwrap_or(WINDOWS_1252);
    encoding.decode(data).0.into_owned()
}

pub fn page(number: u32) -> &'static Encoding {
    let label = match number {
        437 | 850 | 1252 | 0 => return WINDOWS_1252,
        65001 => return UTF_8,
        932 => "shift_jis",
        936 => "gbk",
        949 => "euc-kr",
        950 => "big5",
        866 => "ibm866",
        874 => "windows-874",
        10000 => "macintosh",
        10007 => "x-mac-cyrillic",
        20866 => "koi8-r",
        21866 => "koi8-u",
        1361 => "euc-kr",
        1250..=1258 => {
            return Encoding::for_label(format!("windows-{number}").as_bytes())
                .unwrap_or(WINDOWS_1252);
        }
        28591..=28605 => {
            return Encoding::for_label(format!("iso-8859-{}", number - 28590).as_bytes())
                .unwrap_or(WINDOWS_1252);
        }
        _ => return WINDOWS_1252,
    };
    Encoding::for_label(label.as_bytes()).unwrap_or(WINDOWS_1252)
}
