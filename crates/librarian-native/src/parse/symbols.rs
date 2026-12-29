use librarian_core::layout::{Font, Word};

const SYMBOL_LOW: &str = " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
const SYMBOL_HIGH: &str =
    "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊⟨®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪";
const SYMBOL_TOP: &str = "⟩∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭";
const WINGDINGS: &[(u32, char)] = &[
    (0x28, '☎'),
    (0x2a, '✉'),
    (0x4e, '☠'),
    (0x6c, '●'),
    (0x6d, '○'),
    (0x6e, '■'),
    (0x6f, '□'),
    (0x70, '□'),
    (0x71, '□'),
    (0x72, '□'),
    (0x73, '◆'),
    (0x74, '◆'),
    (0x77, '◆'),
    (0x78, '☒'),
    (0x80, '⓪'),
    (0x81, '①'),
    (0x82, '②'),
    (0x83, '③'),
    (0x84, '④'),
    (0x85, '⑤'),
    (0x86, '⑥'),
    (0x87, '⑦'),
    (0x88, '⑧'),
    (0x89, '⑨'),
    (0x8a, '⑩'),
    (0x8b, '⓿'),
    (0x8c, '❶'),
    (0x8d, '❷'),
    (0x8e, '❸'),
    (0x8f, '❹'),
    (0x90, '❺'),
    (0x91, '❻'),
    (0x92, '❼'),
    (0x93, '❽'),
    (0x94, '❾'),
    (0x95, '❿'),
    (0x9e, '·'),
    (0xa1, '○'),
    (0xa2, '○'),
    (0xa4, '●'),
    (0xa8, '□'),
    (0xaa, '✦'),
    (0xd8, '➢'),
    (0xdf, '←'),
    (0xe0, '→'),
    (0xe1, '↑'),
    (0xe2, '↓'),
    (0xe8, '➔'),
    (0xfb, '✗'),
    (0xfd, '☒'),
    (0xfe, '☑'),
];

pub(crate) fn private(c: char) -> bool {
    matches!(c, '\u{f020}'..='\u{f0ff}')
}

/// Fonts that draw pictures or Greek letters under the codes of a keyboard.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Set {
    Wingdings,
    Wingdings2,
    Wingdings3,
    Webdings,
    Dingbats,
    Symbol,
    /// A set of icons in an order of its own.
    Icons,
    /// A font with signs of its own beside ordinary letters.
    Mixed,
}

const WINGDINGS2: &[(u32, char)] = &[
    (0x4f, '✗'),
    (0x50, '✓'),
    (0x51, '☒'),
    (0x53, '☒'),
    (0xcb, '✚'),
];
const WINGDINGS3: &[(u32, char)] = &[(0x7d, '▶')];
const WEBDINGS: &[(u32, char)] = &[(0x61, '✓'), (0x63, '□'), (0x67, '■'), (0x6e, '●')];
/// The pictures at the codes from 0x21 on, after dingbat-to-unicode by Michael
/// Williamson. The lists above go first and give a plainer sign for the same picture.
const WINGDINGS_ALL: &str = "🖉✂✁👓🕭🕮🕯🕿✆🖂🖃📪📫📬📭🗀🗁🗎🗏🗐🗄⌛🖮🖰🖲🖳🖴🖫🖬✇✍🖎✌🖏👍👎☜☞☝☟🖐☺😐☹💣🕱🏳🏱✈☼🌢❄🕆✞🕈✠✡☪☯🕉☸♈♉♊♋♌♍♎♏♐♑♒♓🙰🙵⚫🔾◼🞏🞐❑❒🞟⧫◆❖⬩⌧⮹⌘🏵🏶🙶🙷▯🄋➀➁➂➃➄➅➆➇➈➉🄌➊➋➌➍➎➏➐➑➒➓🙢🙠🙡🙣🙞🙜🙝🙟∙•⬝⭘🞆🞈🞊🞋🔿▪🞎🟁🟅★🟋🟏🟓🟑⯐⌖⯎⯏⯑✪✰🕐🕑🕒🕓🕔🕕🕖🕗🕘🕙🕚🕛⮰⮱⮲⮳⮴⮵⮶⮷🙪🙫🙕🙔🙗🙖🙐🙑🙒🙓⌫⌦⮘⮚⮙⮛⮈⮊⮉⮋🡨🡪🡩🡫🡬🡭🡯🡮🡸🡺🡹🡻🡼🡽🡿🡾⇦⇨⇧⇩⬄⇳⬁⬀⬃⬂🢬🢭🗶✓🗷🗹";
const WINGDINGS2_ALL: &str = "🖊🖋🖌🖍✄✀🕾🕽🗅🗆🗇🗈🗉🗊🗋🗌🗍📋🗑🗔🖵🖶🖷🖸🖭🖯🖱🖒🖓🖘🖙🖚🖛👈👉🖜🖝🖞🖟🖠🖡👆👇🖢🖣🖑🗴🗸🗵☑⮽☒⮾⮿🛇⦸🙱🙴🙲🙳‽🙹🙺🙻🙦🙤🙥🙧🙚🙘🙙🙛⓪①②③④⑤⑥⑦⑧⑨⑩⓿❶❷❸❹❺❻❼❽❾❿ ☉🌕☽☾⸿✝🕇🕜🕝🕞🕟🕠🕡🕢🕣🕤🕥🕦🕧🙨🙩⋅🞄⦁●○🞅🞇🞉⊙⦿🞌🞍◾■□🞑🞒🞓🞔▣🞕🞖🞗🞘⬩⬥◇🞚◈🞛🞜🞝🞞⬪⬧◊🞠◖◗⯊⯋⯀⯁⬟⯂⬣⬢⯃⯄🞡🞢🞣🞤🞥🞦🞧🞨🞩🞪🞫🞬🞭🞮🞯🞰🞱🞲🞳🞴🞵🞶🞷🞸🞹🞺🞻🞼🞽🞾🞿🟀🟂🟄🟆🟉🟊✶🟌🟎🟐🟒✹🟃🟇✯🟍🟔⯌⯍※⁂";
const WINGDINGS3_ALL: &str = "⭠⭢⭡⭣⭦⭧⭩⭨⭰⭲⭱⭳⭶⭸⭻⭽⭤⭥⭪⭬⭫⭭⭍⮠⮡⮢⮣⮤⮥⮦⮧⮐⮑⮒⮓⮀⮃⭾⭿⮄⮆⮅⮇⮏⮍⮎⮌⭮⭯⎋⌤⌃⌥␣⍽⇪⮸🢠🢡🢢🢣🢤🢥🢦🢧🢨🢩🢪🢫🡐🡒🡑🡓🡔🡕🡗🡖🡘🡙▲▼△▽◀▶◁▷◣◢◤◥🞀🞂🞁 🞃⯅⯆⯇⯈⮜⮞⮝⮟🠐🠒🠑🠓🠔🠖🠕🠗🠘🠚🠙🠛🠜🠞🠝🠟🠀🠂🠁🠃🠄🠆🠅🠇🠈🠊🠉🠋🠠🠢🠤🠦🠨🠪🠬🢜🢝🢞🢟🠮🠰🠲🠴🠶🠸🠺🠹🠻🢘🢚🢙🢛🠼🠾🠽🠿🡀🡂🡁🡃🡄🡆🡅🡇⮨⮩⮪⮫⮬⮭⮮⮯🡠🡢🡡🡣🡤🡥🡧🡦🡰🡲🡱🡳🡴🡵🡷🡶🢀🢂🢁🢃🢄🢅🢇🢆🢐🢒🢑🢓🢔🢖🢕🢗";
const WEBDINGS_ALL: &str = "🕷🕸🕲🕶🏆🎖🖇🗨🗩🗰🗱🌶🎗🙾🙼🗕🗖🗗⏴⏵⏶⏷⏪⏩⏮⏭⏸⏹⏺🗚🗳🛠🏗🏘🏙🏚🏜🏭🏛🏠🏖🏝🛣🔍🏔👁👂🏞🏕🛤🏟🛳🕬🕫🕨🔈🎔🎕🗬🙽🗭🗪🗫⮔✔🚲⬜🛡📦🛱⬛🚑🛈🛩🛰🟈🕴⬤🛥🚔🗘🗙❓🛲🚇🚍⛳⦸⊖🚭🗮⏐🗯🗲 🚹🚺🛉🛊🚼👽🏋⛷🏂🏌🏊🏄🏍🏎🚘🗠🛢💰🏷💳👪🗡🗢🗣✯🖄🖅🖃🖆🖹🖺🖻🕵🕰🖽🖾📋🗒🗓🕮📚🗞🗟🗃🗂🖼🎭🎜🎘🎙🎧💿🎞📷🎟🎬📽📹📾📻🎚🎛📺💻🖥🖦🖧🕹🎮🕻🕼📟🖁🖀🖨🖩🖿🖪🗜🔒🔓🗝📥📤🕳🌣🌤🌥🌦☁🌨🌧🌩🌪🌬🌫🌜🌡🛋🛏🍽🍸🛎🛍Ⓟ♿🛆🖈🎓🗤🗥🗦🗧🛪🐿🐦🐟🐕🐈🙬🙮🙭🙯🗺🌍🌏🌎🕊";
/// The place of a picture among the glyphs of Wingdings, with its code. Some
/// programs store the first for the second.
const PLACES: &[(u32, u32)] = &[
    (0x83, 0xa7),
    (0x84, 0x6e),
    (0x85, 0xa8),
    (0x86, 0x6f),
    (0x89, 0x71),
    (0x99, 0x76),
];
/// What Windows has at the codes from 0x80 to 0x9f.
const WINDOWS: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

fn dingbat(code: u32) -> Option<char> {
    let found = match code {
        0x25 => '☎',
        0x2a => '☛',
        0x2b => '☞',
        0x48 => '★',
        0x6c => '●',
        0x6e => '■',
        0x73 => '▲',
        0x74 => '▼',
        0x75 => '◆',
        0x77 => '◗',
        0xa8 => '♣',
        0xa9 => '♦',
        0xaa => '♥',
        0xab => '♠',
        0xd5 => '→',
        0xd6 => '↔',
        0xd7 => '↕',
        0x21..=0x7e => return char::from_u32(0x2700 + code - 0x20),
        0xa1..=0xa7 => return char::from_u32(0x2761 + code - 0xa1),
        0xac..=0xb5 => return char::from_u32(0x2460 + code - 0xac),
        0xb6..=0xd4 => return char::from_u32(0x2776 + code - 0xb6),
        0xd8..=0xef | 0xf1..=0xfe => return char::from_u32(0x2798 + code - 0xd8),
        _ => return None,
    };
    Some(found)
}

impl Set {
    pub fn of(font: &str) -> Option<Self> {
        let name = font.rsplit('+').next().unwrap_or(font).to_lowercase();
        let name: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
        let has = |part: &str| name.contains(part);
        Some(match () {
            () if has("wingdings2") => Self::Wingdings2,
            () if has("wingdings3") => Self::Wingdings3,
            () if has("wingdings") => Self::Wingdings,
            () if has("webdings") => Self::Webdings,
            () if has("dingbats") || has("monotypesorts") => Self::Dingbats,
            () if name.starts_with("symbol") || has("euclidsymbol") => Self::Symbol,
            () if ["icons", "icomoon", "awesome"].iter().any(|part| has(part)) => Self::Icons,
            () if has("symbol") => Self::Mixed,
            () => return None,
        })
    }

    fn table(self) -> &'static [(u32, char)] {
        match self {
            Self::Wingdings => WINGDINGS,
            Self::Wingdings2 => WINGDINGS2,
            Self::Wingdings3 => WINGDINGS3,
            Self::Webdings => WEBDINGS,
            Self::Dingbats | Self::Symbol | Self::Icons | Self::Mixed => &[],
        }
    }

    fn pictures(self) -> &'static str {
        match self {
            Self::Wingdings => WINGDINGS_ALL,
            Self::Wingdings2 => WINGDINGS2_ALL,
            Self::Wingdings3 => WINGDINGS3_ALL,
            Self::Webdings => WEBDINGS_ALL,
            Self::Dingbats | Self::Symbol | Self::Icons | Self::Mixed => "",
        }
    }

    fn picture(self, code: u32) -> Option<char> {
        match self {
            Self::Dingbats => dingbat(code),
            Self::Symbol | Self::Mixed => {
                let (table, first) = match code {
                    0x20..=0x7e => (SYMBOL_LOW, 0x20),
                    0xa0..=0xef => (SYMBOL_HIGH, 0xa0),
                    0xf1..=0xfe => (SYMBOL_TOP, 0xf1),
                    _ => return None,
                };
                table.chars().nth((code - first) as usize)
            }
            _ => {
                let found = self.table().iter().find(|(from, _)| *from == code);
                let other = || {
                    self.pictures()
                        .chars()
                        .nth(code.checked_sub(0x21)? as usize)
                };
                found
                    .map(|(_, to)| *to)
                    .or_else(other)
                    .filter(|c| *c != ' ')
            }
        }
    }

    fn draws(self, c: char) -> bool {
        match self {
            Self::Dingbats => matches!(c, '①'..='⑩' | '■'..='◿' | '☀'..='➿' | '←'..='↕'),
            Self::Symbol | Self::Mixed => {
                c == 'µ'
                    || [SYMBOL_LOW, SYMBOL_HIGH, SYMBOL_TOP]
                        .iter()
                        .any(|t| t.contains(c))
            }
            _ => self.pictures().contains(c) || self.table().iter().any(|(_, to)| *to == c),
        }
    }

    /// The code behind a character that the font cannot draw.
    fn code(self, c: char) -> Option<u32> {
        let own = u32::from(c);
        if self == Self::Mixed || self.draws(c) {
            return None;
        }
        match own {
            0x01 | 0x03..=0x08 | 0x0e..=0x1f if self != Self::Symbol => Some(own),
            0x21..=0x7e | 0xa1..=0xff => Some(own),
            0x80..=0x9f if self == Self::Wingdings => {
                let place = PLACES.iter().find(|(place, _)| *place == own);
                place.map(|(_, code)| *code)
            }
            0x80..=0x9f => None,
            _ => {
                let at = WINDOWS.chars().position(|other| other == c)?;
                Some(0x80 + at as u32)
            }
        }
    }

    /// What the font draws for a character of the file, when that is another one. A
    /// picture without a character of its own keeps its code in the private area.
    pub fn read(self, c: char) -> Option<char> {
        if private(c) {
            return self.picture(u32::from(c) - 0xf000);
        }
        let code = self.code(c)?;
        self.picture(code).or_else(|| {
            let pictures = self != Self::Symbol;
            char::from_u32(0xf000 + code).filter(|_| pictures)
        })
    }
}

/// Parts of large brackets, signs and old figures at the private codes of Adobe's
/// glyph list.
fn adobe(c: char) -> Option<char> {
    const PIECES: &str = "⎷⏐⎯®©™⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪⎮⎞⎟⎠⎤⎥⎦⎫⎬⎭";
    let code = u32::from(c);
    match code {
        0xf6d9..=0xf6db => "©®™".chars().nth((code - 0xf6d9) as usize),
        0xf730..=0xf739 => char::from_u32(code - 0xf700),
        0xf8e5..=0xf8fe => PIECES.chars().nth((code - 0xf8e5) as usize),
        _ => None,
    }
}

/// The line of a fraction or of a root in the equation fonts of Hancom.
pub(crate) const BAR: char = '\u{e06d}';

/// The equation fonts of Hancom's word processor, which is the common one in Korea, have
/// their letters and signs at private codes.
pub(crate) fn equation(font: &str, c: char) -> Option<char> {
    const RUNS: [(u32, &str); 13] = [
        (0xe000, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
        (0xe01a, "abcdefghijklmnopqrstuvwxyz1234567890!"),
        (0xe044, "()−=+[]{}|"),
        (0xe04f, ":"),
        (0xe052, ",./<>"),
        (0xe05b, "∫√"),
        (0xe067, "∑"),
        (0xe078, "⎧⎨⎩⎪⎛⎜⎝⎞⎟⎠"),
        (0xe085, "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩαβγδεζηθικλμνξοπρστυφχψω"),
        (0xe0bd, "εϑϖϱςφ"),
        (0xe0c4, "∂"),
        (0xe0e5, "abcdefghijklmnopqrstuvwxyz"),
        (0xe100, "⎡⎢⎤⎣⎦⎥"),
    ];
    let code = u32::from(c);
    if !(0xe000..=0xe105).contains(&code) {
        return None;
    }
    let name = font.rsplit('+').next().unwrap_or(font).to_lowercase();
    if !name.starts_with("hyhwpeq") && !name.starts_with("hancomeqn") {
        return None;
    }
    let sign = RUNS.iter().rev().find(|(first, _)| *first <= code);
    let sign = sign.and_then(|(first, signs)| signs.chars().nth((code - first) as usize));
    sign.or((c == BAR).then_some(BAR))
}

/// Thai fonts keep their raised and shifted marks, and two letters without their foot,
/// at private codes. Those of Windows and of the Macintosh have different ones.
pub(crate) fn thai(c: char) -> Option<char> {
    const SHIFTED: &str = "\u{e10}\u{e34}\u{e35}\u{e36}\u{e37}\u{e48}\u{e49}\u{e4a}\u{e4b}\u{e4c}\u{e48}\u{e49}\u{e4a}\u{e4b}\u{e4c}\u{e0d}\u{e31}\u{e4d}\u{e47}\u{e48}\u{e49}\u{e4a}\u{e4b}\u{e4c}\u{e38}\u{e39}\u{e3a}";
    const APPLE: &str = "\u{e31}\u{e34}\u{e35}\u{e36}\u{e37}\u{e47}\u{e48}\u{e48}\u{e48}\u{e49}\u{e49}\u{e49}\u{e4a}\u{e4a}\u{e4a}\u{e4b}\u{e4b}\u{e4b}\u{e4c}\u{e4c}\u{e4c}\u{e4d}\u{e0d}\u{e38}\u{e39}\u{e3a}\u{e10}";
    let read = |marks: &str, first: u32| {
        let place = u32::from(c).checked_sub(first)?;
        marks.chars().nth(place as usize)
    };
    read(APPLE, 0xf884).or_else(|| read(SHIFTED, 0xf700))
}

pub(crate) fn decoded(font: &str, c: char) -> Option<char> {
    let set = Set::of(font);
    let icons = set == Some(Set::Icons);
    adobe(c).filter(|_| !icons).or_else(|| set?.read(c))
}

/// Word processors draw the hollow bullet of a list as the letter `o` of a
/// typewriter face before the words of the item. The filled bullet of Symbol is
/// its glyph 120, and some programs store that number as the code, which is `ξ`.
pub(crate) fn letter_bullets(words: &mut [Word], fonts: &[Font]) {
    let typed = |word: &Word| fonts.get(word.font as usize).is_some_and(|f| f.mono);
    let level = |a: &Word, b: &Word| a.bbox.y < b.bbox.bottom() && b.bbox.y < a.bbox.bottom();
    for at in 1..words.len() {
        let (before, rest) = words.split_at_mut(at);
        let (mark, next) = (&before[at - 1], &rest[0]);
        let gap = (next.bbox.x - mark.bbox.right()).max(mark.bbox.x - next.bbox.right());
        let opens = at < 2 || !level(&before[at - 2], mark);
        let symbol = |word: &Word| {
            let font = fonts.get(word.font as usize);
            font.is_some_and(|f| Set::of(&f.name) == Some(Set::Symbol))
        };
        let bullet = match mark.text.as_str() {
            "o" if typed(mark) && !typed(next) && gap > 0.4 * mark.bbox.w => "◦",
            "ξ" if symbol(mark) && !symbol(next) && gap > 2.0 * mark.bbox.w => "•",
            _ => continue,
        };
        if opens && !mark.rotated && level(mark, next) {
            before[at - 1].text = bullet.into();
        }
    }
}

/// The sign for a series of sets or terms in place of the one between two of them. The
/// fonts of large signs hold only the first kind, often under the code of the second.
pub(crate) fn grown(c: char) -> char {
    match c {
        '∪' => '⋃',
        '∩' => '⋂',
        '∨' => '⋁',
        '∧' => '⋀',
        '⊕' => '⨁',
        '⊗' => '⨂',
        '⊙' => '⨀',
        '⊎' => '⨄',
        '⊔' => '⨆',
        'Σ' => '∑',
        'Π' => '∏',
        c => c,
    }
}

/// Whether a font has the signs of TeX that grow with a formula.
pub(crate) fn large(font: &str) -> bool {
    const FONTS: [&str; 7] = [
        "cmex",
        "mtex",
        "lmmathextension",
        "euex",
        "txex",
        "pxex",
        "texcmmathsextension",
    ];
    let name = font.rsplit('+').next().unwrap_or(font);
    let name = name.trim_start_matches('X').to_ascii_lowercase();
    FONTS.iter().any(|own| name.starts_with(own))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_equation_fonts_of_hancom_are_read() {
        let read = |c| super::equation("INPILL+HyhwpEQ", c);
        let known = "xy2=\u{2212}0θπΔ∂⎦";
        let codes = "\u{e0fc}\u{e0fd}\u{e035}\u{e047}\u{e046}\u{e03d}\u{e0a4}\u{e0ac}\u{e088}\u{e0c4}\u{e104}";
        assert_eq!(codes.chars().filter_map(read).collect::<String>(), known);
        assert_eq!(read(super::BAR), Some(super::BAR));
        assert_eq!(read('\u{e043}'), None);
        assert_eq!(super::equation("Batang", '\u{e0fc}'), None);
    }

    #[test]
    fn the_private_codes_of_adobe_are_read() {
        for (code, c) in [('\u{f734}', '4'), ('\u{f8eb}', '⎛'), ('\u{f8fe}', '⎭')] {
            assert_eq!(decoded("Times", code), Some(c));
        }
        assert_eq!(decoded("Times", '\u{f700}'), None);
        assert_ne!(decoded("FontAwesome5Free-Solid", '\u{f6d9}'), Some('©'));
        assert_eq!(super::thai('\u{f70a}'), Some('\u{e48}'));
        assert_eq!(super::thai('\u{f71a}'), Some('\u{e3a}'));
        assert_eq!(super::thai('\u{f71b}'), None);
        assert_eq!(super::thai('\u{f88b}'), Some('\u{e48}'));
        assert_eq!(super::thai('\u{f89e}'), Some('\u{e10}'));
    }

    use super::{Font, SYMBOL_HIGH, SYMBOL_LOW, SYMBOL_TOP, Word, decoded, letter_bullets};

    #[test]
    fn a_letter_set_before_an_item_as_its_bullet_is_one() {
        let word = |text: &str, x: f32, y: f32, font: u32| {
            let mut word = Word {
                text: text.into(),
                font,
                ..Word::default()
            };
            (word.bbox.x, word.bbox.y, word.bbox.w, word.bbox.h) = (x, y, 6.0, 6.0);
            word
        };
        let mono = Font {
            mono: true,
            ..Font::default()
        };
        let mut words = vec![
            word("o", 72.0, 100.0, 1),
            word("Invitations", 90.0, 100.0, 0),
            word("o", 108.0, 100.0, 1),
            word("Brasil", 126.0, 100.0, 0),
            word("o", 72.0, 120.0, 1),
            word("is", 80.0, 120.0, 0),
            word("o", 72.0, 140.0, 0),
            word("Senado", 90.0, 140.0, 0),
            word("ξ", 72.0, 160.0, 2),
            word("Feiten", 100.0, 160.0, 0),
            word("ξ", 72.0, 180.0, 2),
            word("denotes", 80.0, 180.0, 0),
        ];
        let symbol = Font {
            name: "SymbolMT".into(),
            ..Font::default()
        };
        letter_bullets(&mut words, &[Font::default(), mono, symbol]);
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "◦",
                "Invitations",
                "o",
                "Brasil",
                "o",
                "is",
                "o",
                "Senado",
                "•",
                "Feiten",
                "ξ",
                "denotes"
            ]
        );
    }

    #[test]
    fn symbol_positions_follow_the_adobe_encoding() {
        assert_eq!(SYMBOL_LOW.chars().count(), 0x7f - 0x20);
        assert_eq!(SYMBOL_HIGH.chars().count(), 0xf0 - 0xa0);
        assert_eq!(SYMBOL_TOP.chars().count(), 0xff - 0xf1);
        for (code, expected) in [
            (0xf057, 'Ω'),
            (0xf06d, 'μ'),
            (0xf0b0, '°'),
            (0xf0b3, '≥'),
            (0xf0e5, '∑'),
            (0xf0fe, '⎭'),
        ] {
            assert_eq!(
                decoded("ABCDEF+SymbolMT", char::from_u32(code).unwrap()),
                Some(expected)
            );
        }
        assert_eq!(decoded("ArialMT", '\u{f057}'), None);
    }

    #[test]
    fn a_letter_in_a_pictograph_font_is_the_code_of_a_picture() {
        for (font, given, drawn) in [
            ("LBLIJR+Wingdings-Regular", 'l', Some('●')),
            ("Wingdings", '§', Some('▪')),
            ("Wingdings", 'Ÿ', Some('•')),
            ("Wingdings", '\u{83}', Some('▪')),
            ("Wingdings", '✓', None),
            ("Wingdings", '•', None),
            ("Wingdings", '!', Some('🖉')),
            ("Wingdings", '\u{f0ac}', Some('✶')),
            ("Wingdings 2", 'ù', Some('⁂')),
            ("Wingdings 2", '\u{f07f}', None),
            ("Wingdings 3", '\u{f0f0}', Some('🢗')),
            ("Webdings", 'ÿ', Some('🕊')),
            ("Wingdings 2", 'P', Some('✓')),
            ("MonotypeSorts", 'l', Some('●')),
            ("ZapfDingbatsITCbyBT-Regular", 'r', Some('❒')),
            ("ZapfDingbats", 'ñ', Some('➱')),
            ("GFSDUZ+Symbol", 'W', Some('Ω')),
            ("Symbol", '³', Some('≥')),
            ("Symbol", '×', None),
            ("Symbol", '(', None),
            ("SymbolMT", 'µ', None),
            ("Segoe UI Symbol", 'W', None),
            ("BIGOSZ+GLYPHICONS-Regular", 'Ô', Some('\u{f0d4}')),
            ("Wingdings", '\u{1}', Some('\u{f001}')),
        ] {
            assert_eq!(decoded(font, given), drawn, "{font} {given}");
        }
    }
}
