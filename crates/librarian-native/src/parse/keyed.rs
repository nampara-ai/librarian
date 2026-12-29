//! Typefaces that draw Bengali or Hindi under the codes of Latin letters, in the order
//! of drawing: the vowel sign i before its consonant, the hook of an r behind it.
use std::{collections::HashMap, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keys {
    /// The typefaces of Bijoy, such as SutonnyMJ.
    Bijoy,
    /// Kruti Dev and DevLys. In some of them the double curly quotes are the letter sha
    /// and the single ones ssa.
    Kruti,
    /// In others it is the other way round.
    KrutiPlain,
}

/// The hook of an r, which is spoken before the letters that it stands on.
const HOOK: char = '\u{e000}';
/// An i with such a hook.
const HOOKED: &str = "\u{e001}";
/// The table holds each key with what it draws. After the credits in NOTICE, the codes
/// that the sources give in different ways were settled by printed pages.
const BIJOY: &str = "A অ  B ই  C ঈ  D উ  E ঊ  F ঋ  G এ  H ঐ  I ও  J ঔ  K ক  L খ  M গ  N ঘ \
     O ঙ  P চ  Q ছ  R জ  S ঝ  T ঞ  U ট  V ঠ  W ড  X ঢ  Y ণ  Z ত  _ থ  ` দ \
     a ধ  b ন  c প  d ফ  e ব  f ভ  g ম  h য  i র  j ল  k শ  l ষ  m স  n হ \
     o ড়  p ঢ়  q য়  r ৎ  s ং  t ঃ  u ঁ  0 ০  1 ১  2 ২  3 ৩  4 ৪  5 ৫ \
     6 ৬  7 ৭  8 ৮  9 ৯  v া  w ি  x ী  y ু  z ু  “ ু  – ু  æ ু  ~ ূ  ƒ ূ \
     ‚ ূ  „ ৃ  … ৃ  † ে  ‡ ে  ˆ ৈ  ‰ ৈ  Š ৗ  & ্  © \u{e000}  ¨ ্য  ª ্র \
     « ্র  Ö ্র  ^ ্ব  Ÿ ্ব  ¡ ্ব  ¦ ্ব  ¬ ্ল  \u{ad} ্ল  ¥ ্ম  § ্ম  œ ্ন \
     è ্ণ  ‹ ্ক  Œ ্ক্র  — ্ত  Í ্ত  ‘ ্তু  ’ ্থ  ¢ ্ভ  £ ্ভ্র  ú ্প \
     ¿ ্ত্র  • ঙ্  ” চ্  ˜ দ্  ™ দ্  š ন্  › ন্  ¤ ম্  ® ষ্  ¯ স্  ° ক্ক \
     ± ক্ট  ² ক্ষ্ম  ³ ক্ত  ´ ক্ম  µ ক্র  ¶ ক্ষ  ÿ ক্ষ  · ক্স  ¸ গু  ¹ জ্ঞ \
     º গ্দ  » গ্ধ  ¼ ঙ্ক  ½ ঙ্গ  ¾ জ্জ  À জ্ঝ  Á জ্ঞ  Â ঞ্চ  Ã ঞ্ছ  Ä ঞ্জ \
     Å ঞ্ঝ  Æ ট্ট  Ç ড্ড  È ণ্ট  É ণ্ঠ  Ê ণ্ড  Ë ত্ত  Ì ত্থ  Î ত্র  Ï দ্দ \
     × দ্ধ  Ø দ্ব  Ù দ্ম  Ú ন্ঠ  Û ন্ড  Ü ন্ধ  Ý ন্স  Þ প্ট  ß প্ত  à প্প \
     á প্স  â ব্জ  ã ব্দ  ä ব্ধ  å ভ্র  ç ম্ফ  é ল্ক  ê ল্গ  ë ল্ট  ì ল্ড \
     í ল্প  î ল্ফ  ï শু  ð শ্চ  ñ শ্ছ  ò ষ্ণ  ó ষ্ট  ô ষ্ঠ  õ ষ্ফ  ö স্খ \
     ÷ স্ট  ø স্ন  ù স্ফ  û হু  ü হৃ  ý হ্ন  þ হ্ম  | ।  Ò “  Ó ”  Ô ‘  Õ ’ \
     Ð –  Ñ —  − ্ল  Av আ  i¨ র\u{200d}্য  Mø গ্ল  cø প্ল  eø ব্ল  jø ল্ল \
     kø শ্ল  ¤ø ম্ল  ¯ø স্ল";
const KRUTI: &str = "ñ ॰  å ०  ƒ १  „ २  … ३  † ४  ‡ ५  ˆ ६  ‰ ७  Š ८  ‹ ९  ¶+ फ़्  d+ क़ \
     [+k ख़  [+ ख़्  x+ ग़  T+ ज़्  t+ ज़  M+ ड़  <+ ढ़  Q+ फ़  ;+ य़  j+ ऱ \
     u+ ऩ  Ùk त्त  Ù त्त्  ä क्त  – दृ  — कृ  é न्न  ™ न्न्  à ह्न  á ह्य \
     â हृ  ã ह्म  ºz ह्र  º ह्  í द्द  {k क्ष  { क्ष्  = त्र  « त्र् \
     Nî छ्य  Vî ट्य  Bî ठ्य  Mî ड्य  <î ढ्य  | द्य  K ज्ञ  } द्व  J श्र \
     Vª ट्र  Mª ड्र  <ªª ढ्र  Nª छ्र  Ø क्र  Ý फ्र  æ द्र  ç प्र  Á प्र \
     xz ग्र  # रु  : रू  v‚ ऑ  vks ओ  vkS औ  vk आ  v अ  b± ईं  Ã ई  bZ ई \
     b इ  m उ  Å ऊ  ,s ऐ  , ए  _ ऋ  ô क्क  d क  Dk क  D क्  [k ख  [ ख्  x ग \
     Xk ग  X ग्  Ä घ  ?k घ  ? घ्  ³ ङ  p च  Pk च  P च्  N छ  t ज  Tk ज \
     T ज्  > झ  ÷ झ्  ¥ ञ  ê ट्ट  ë ट्ठ  V ट  B ठ  ì ड्ड  ï ड्ढ  M ड  < ढ \
     .k ण  . ण्  r त  Rk त  R त्  Fk थ  F थ्  ) द्ध  n द  /k ध  èk ध  / ध् \
     Ë ध्  è ध्  u न  Uk न  U न्  i प  Ik प  I प्  Q फ  ¶ फ्  c ब  Ck ब \
     C ब्  Hk भ  H भ्  e म  Ek म  E म्  ; य  ¸ य्  j र  y ल  Yk ल  Y ल् \
     G ळ  o व  Ok व  O व्  'k श  ' श्  \"k ष  \" ष्  l स  Lk स  L स्  g ह \
     È ीं  z ्र  Ì द्द  Í ट्ट  Î ट्ठ  Ï ड्ड  Ñ कृ  Ò भ  Ó ्य  Ô ड्ढ  Ö झ् \
     Ük श  Ü श्  ª ्र  ‚ ॉ  ks ो  kS ौ  k ा  h ी  q ु  w ू  ` ृ  s े  S ै \
     ® ैं  a ं  ¡ ँ  % ः  W ॅ  • ऽ  · ऽ  ∙ ऽ  ~j ्र  ~ ्  + ़  \\ ?  ^ ‘ \
     * ’  Þ “  ß ”  ( ;  ¼ (  ½ )  ¿ {  À }  ¾ =  A ।  - .  & -  Œ ॰  ] , \
     @ /  ± \u{e000}ं  Æ \u{e001}\u{e000}  É \u{e001}\u{e000}ं  Ç िं  ¯ िं \
     Ê ी\u{e000}  Z \u{e000}  f ि  $ +";

type Table = HashMap<&'static str, &'static str>;

fn table(text: &'static str) -> Table {
    let mut parts = text.split_whitespace();
    std::iter::from_fn(|| parts.next().zip(parts.next())).collect()
}

static TABLES: LazyLock<[Table; 3]> = LazyLock::new(|| {
    let quoted = |sounds: [&'static str; 2]| {
        let mut table = table(KRUTI);
        table.extend([
            ("‘", sounds[0]),
            ("’", sounds[0]),
            ("“", sounds[1]),
            ("”", sounds[1]),
        ]);
        table
    };
    [table(BIJOY), quoted(["ष्", "श्"]), quoted(["श्", "ष्"])]
});

/// The keys of a typeface with a known name.
pub fn named(family: &str) -> Option<Keys> {
    let name: String = family.chars().filter(|c| c.is_alphanumeric()).collect();
    if name.ends_with("MJ") && !name.ends_with("OMJ") && !name.ends_with("EMJ") {
        return Some(Keys::Bijoy);
    }
    let name = name.to_lowercase();
    (name.starts_with("krutidev") || name.starts_with("devlys")).then_some(Keys::Kruti)
}

/// The place in the table of its script. The tables have the same order.
fn place(c: char) -> u32 {
    let code = u32::from(c);
    if (0x900..0xa00).contains(&code) {
        code % 0x80
    } else {
        0
    }
}

fn consonant(c: char) -> bool {
    matches!(place(c), 0x15..=0x39)
}

fn dotted(c: char) -> bool {
    place(c) == 0x3c
}

fn halved(c: char) -> bool {
    place(c) == 0x4d
}

/// A vowel sign that is drawn before the letters that it follows in speech.
fn leads(c: char, keys: Keys) -> bool {
    place(c) == 0x3f || keys == Keys::Bijoy && matches!(place(c), 0x47 | 0x48)
}

fn nasal(c: char) -> bool {
    matches!(place(c), 0x01..=0x03)
}

fn vowel(c: char) -> bool {
    matches!(place(c), 0x3e..=0x4c | 0x57)
}

/// What the keys draw, from left to right.
fn drawn(text: &str, keys: Keys) -> String {
    let table = &TABLES[keys as usize];
    let mut drawn = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let ends = rest.char_indices().map(|(at, c)| at + c.len_utf8());
        let ends: Vec<usize> = ends.take(3).collect();
        let known = |end: &usize| Some((*end, *table.get(&rest[..*end])?));
        let before = text[..text.len() - rest.len()].chars().next_back();
        let (end, part) = match first {
            // A dash, but between two letters the conjunct nda.
            'Ð' if keys == Keys::Bijoy && before.is_some() && ends.len() > 1 => (ends[0], "ণ্ড"),
            '%' if before.is_some_and(|c| c.is_ascii_digit()) => (ends[0], "%"),
            _ => match ends.iter().rev().find_map(known) {
                Some(found) => found,
                None => (ends[0], &rest[..ends[0]]),
            },
        };
        let twice = drawn.ends_with(halved) && part.starts_with(halved);
        drawn.extend(part.chars().skip(usize::from(twice)));
        rest = &rest[end..];
    }
    // The stroke that makes a half letter whole has the code of the long a.
    let whole = drawn
        .replace(HOOKED, "\u{e000}ि")
        .replace("\u{94d}\u{93e}", "");
    whole.replace("ाॅ", "ॉ").replace("आॅ", "ऑ")
}

/// The end of a chain of consonants.
fn chain(signs: &[char], mut at: usize) -> usize {
    let is = |at: usize, test: fn(char) -> bool| signs.get(at).copied().is_some_and(test);
    while is(at, consonant) {
        at += 1;
        at += usize::from(is(at, dotted));
        let joiner = usize::from(is(at, |c| c == '\u{200d}'));
        if !(is(at + joiner, halved) && is(at + joiner + 1, consonant)) {
            break;
        }
        at += joiner + 1;
    }
    at
}

/// A word in the order of speech.
pub fn read(text: &str, keys: Keys) -> String {
    let signs: Vec<char> = drawn(text, keys).nfd().collect();
    let mut spoken = String::new();
    let mut lead = String::new();
    let mut at = 0;
    while let Some(&sign) = signs.get(at) {
        if leads(sign, keys) || !lead.is_empty() && (sign == HOOK || nasal(sign)) {
            lead.push(sign);
            at += 1;
            continue;
        }
        let mut end = chain(&signs, at);
        if end == at {
            spoken.extend(lead.drain(..));
            spoken.push(sign);
            at += 1;
            continue;
        }
        let mut body: String = signs[at..end].iter().collect();
        let mut hook = lead.contains(HOOK);
        let (mut vowels, mut nasals): (String, String) = lead
            .drain(..)
            .filter(|c| *c != HOOK)
            .partition(|c| !nasal(*c));
        let short = vowels.starts_with('ि');
        while let Some(&sign) = signs.get(end) {
            let joined = halved(sign) && chain(&signs, end + 1) > end + 1;
            if sign == HOOK {
                hook = true;
            } else if joined && (hook || !vowels.is_empty() || !nasals.is_empty()) {
                let next = chain(&signs, end + 1);
                body.extend(&signs[end..next]);
                end = next;
                continue;
            } else if nasal(sign) {
                if !nasals.contains(sign) {
                    nasals.push(sign);
                }
            } else if vowel(sign) && !leads(sign, keys) {
                // Some letters are typed with a stroke that they already have.
                if !(short && sign == 'ा') {
                    vowels.push(sign);
                }
            } else {
                break;
            }
            end += 1;
        }
        if hook {
            spoken.push_str(if keys == Keys::Bijoy {
                "র্"
            } else {
                "र्"
            });
        }
        spoken.extend([body, vowels, nasals]);
        at = end;
    }
    spoken.push_str(&lead);
    let spoken = spoken.replace(
        HOOK,
        if keys == Keys::Bijoy {
            "র্"
        } else {
            "र्"
        },
    );
    spoken.nfc().collect()
}
