//! A narrow inventory of the explicitly named glyphs in an embedded
//! Computer Modern or AMS subset. Read declarations only. The glyphs
//! named in the inventory are candidates, never a PDF character map.

pub(super) struct Subset {
    name: String,
    declared: String,
    present: [bool; 256],
}

impl Subset {
    pub(super) fn read(bytes: &[u8]) -> Option<Self> {
        let start = &bytes[..bytes.len().min(65_536)];
        let command = b"eexec";
        let stop = start.windows(command.len()).position(|s| s == command)?;
        if !start[stop.checked_sub(1)?].is_ascii_whitespace()
            || !start.get(stop + command.len())?.is_ascii_whitespace()
        {
            return None;
        }
        let header = std::str::from_utf8(&start[..stop]).ok()?;
        if !header.is_ascii() {
            return None;
        }
        let mut lines = header.lines().map(str::trim);
        let version = lines
            .next()?
            .strip_prefix("%!PS-AdobeFont-1.0: ")?
            .split_ascii_whitespace()
            .next()?;
        let mut declared = None;
        let mut kind = false;
        let mut units = false;
        for line in lines.by_ref() {
            if line.starts_with("/Encoding") {
                if line != "/Encoding 256 array" {
                    return None;
                }
                break;
            }
            if line.starts_with("/FontType") {
                if kind || line != "/FontType 1 def" {
                    return None;
                }
                kind = true;
            }
            if line.starts_with("/FontMatrix") {
                if units || line != "/FontMatrix [0.001 0 0 0.001 0 0 ]readonly def" {
                    return None;
                }
                units = true;
            }
            if line.starts_with("/FontName") {
                let name = line.strip_prefix("/FontName /")?.strip_suffix(" def")?;
                let (tag, base) = name.split_once('+')?;
                if declared.is_some()
                    || tag.len() != 6
                    || !tag.bytes().all(|b| b.is_ascii_uppercase())
                    || base != version
                {
                    return None;
                }
                declared = Some(name);
            }
        }
        if !(kind && units) || lines.next()? != "0 1 255 {1 index exch /.notdef put} for" {
            return None;
        }
        let mut present = [false; 256];
        let mut closed = false;
        for line in lines.by_ref() {
            if line == "readonly def" {
                closed = true;
                break;
            }
            let (n, label) = line
                .strip_prefix("dup ")?
                .strip_suffix(" put")?
                .split_once(" /")?;
            let code = n.parse::<u8>().ok()?;
            if std::mem::replace(&mut present[code as usize], true)
                || label.is_empty()
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._".contains(&b))
            {
                return None;
            }
            let matches = if version.starts_with("MSBM") {
                if code.is_ascii_uppercase()
                    || (label.len() == 1 && label.as_bytes()[0].is_ascii_uppercase())
                {
                    label.as_bytes() == [code]
                } else {
                    true
                }
            } else {
                [(3, "asteriskmath"), (50, "element"), (51, "owner")]
                    .iter()
                    .all(|&(slot, name)| (code == slot) == (name == label))
            };
            if !matches {
                return None;
            }
        }
        // Some producers reset the encoding after listing available
        // outlines. No inference about the active code follows from it.
        let mut rest = lines.peekable();
        if rest.peek() == Some(&"/Encoding StandardEncoding def") {
            rest.next();
        }
        if !closed || !rest.eq(["currentdict end", "currentfile"]) {
            return None;
        }
        Some(Self {
            name: version.to_owned(),
            declared: declared?.to_owned(),
            present,
        })
    }

    // PDFium can report the plain family. If it gives a subset tag,
    // the tag must match the declaration in this object's own embedded bytes.
    pub(super) fn owns(&self, face: &str, reported: &str) -> bool {
        self.name == face && (reported == face || reported == self.declared)
    }

    pub(super) fn confirms(
        &self,
        face: &str,
        original: char,
        bounds: [f32; 4],
        printed: char,
    ) -> bool {
        self.name == face
            && match printed {
                '∗' => self.present[3],
                '∈' => self.present[50],
                '∋' => self.present[51],
                'ℝ' => {
                    original == 'R'
                        && self.present[original as usize]
                        && (b'A'..=b'Z')
                            .filter(|&b| self.present[b as usize] && near(bounds, capital(b)))
                            .count()
                            == 1
                }
                _ => false,
            }
    }
}

// AFM boxes in thousandths of an em, using both horizontal bearings
// to separate capitals with the same ink width. The small allowance
// covers rounding and the two MSBM metric sets at sizes 5 through 10.
fn near(observed: [f32; 4], metrics: [i16; 4]) -> bool {
    observed
        .into_iter()
        .zip(metrics)
        .all(|(x, y)| (x - f32::from(y)).abs() <= 2.1)
}

fn capital(c: u8) -> [i16; 4] {
    const EDGES: [(i16, i16); 26] = [
        (17, 703),
        (9, 621),
        (37, 685),
        (16, 691),
        (14, 639),
        (14, 583),
        (37, 748),
        (17, 761),
        (20, 369),
        (6, 476),
        (24, 769),
        (14, 639),
        (17, 925),
        (25, 702),
        (33, 745),
        (16, 599),
        (33, 745),
        (16, 703),
        (29, 530),
        (33, 635),
        (16, 708),
        (1, 720),
        (8, 992),
        (19, 705),
        (19, 703),
        (28, 636),
    ];
    let (l, r) = EDGES[(c - b'A') as usize];
    let base = match c {
        b'J' => -75,
        b'Q' => -179,
        b'S' => -12,
        b'C' | b'G' | b'N' | b'O' | b'U' | b'V' | b'W' => -19,
        _ => 0,
    };
    let top = if matches!(c, b'A' | b'C' | b'G' | b'O' | b'Q' | b'S') {
        704
    } else {
        685
    };
    [l, base, r, top]
}

pub(super) fn candidate(original: char, face: &str, bounds: [f32; 4]) -> Option<char> {
    let family = if original == '→' { "CMSY" } else { "MSBM" };
    let tail = face.strip_prefix(family)?;
    let design = ["5", "6", "7", "8", "9", "10"]
        .iter()
        .position(|&s| s == tail)?;
    // Other capitals can share the same advances and bounding box.
    // Keep their text-layer scalars until their outlines can be verified.
    if original == 'R' {
        return near(bounds, capital(b'R')).then_some('ℝ');
    }
    if original != '→' {
        return None;
    }
    let (l, r) = [
        (139, 597),
        (105, 533),
        (89, 495),
        (70, 460),
        (67, 446),
        (65, 434),
    ][design];
    if near(bounds, [l, 34, r, 465]) {
        return Some('∗');
    }
    let pair = [
        [160, -101, 784, 601],
        [125, -89, 707, 589],
        [108, -76, 661, 577],
        [88, -64, 619, 564],
        [86, -51, 598, 552],
        [83, -40, 583, 540],
    ][design];
    // Both orientations share the same box. Resolve it in the image.
    near(bounds, pair).then_some('∈')
}
