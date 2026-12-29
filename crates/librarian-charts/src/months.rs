//! Names of the months in the languages of the reports that have charts.

pub type Language = usize;

const NAMES: [[&str; 12]; 14] = [
    [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ],
    [
        "januar",
        "februar",
        "märz",
        "april",
        "mai",
        "juni",
        "juli",
        "august",
        "september",
        "oktober",
        "november",
        "dezember",
    ],
    [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ],
    [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ],
    [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ],
    [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ],
    [
        "januari",
        "februari",
        "maart",
        "april",
        "mei",
        "juni",
        "juli",
        "augustus",
        "september",
        "oktober",
        "november",
        "december",
    ],
    [
        "januari",
        "februari",
        "mars",
        "april",
        "maj",
        "juni",
        "juli",
        "augusti",
        "september",
        "oktober",
        "november",
        "december",
    ],
    [
        "januar",
        "februar",
        "marts",
        "april",
        "maj",
        "juni",
        "juli",
        "august",
        "september",
        "oktober",
        "november",
        "december",
    ],
    [
        "styczeń",
        "luty",
        "marzec",
        "kwiecień",
        "maj",
        "czerwiec",
        "lipiec",
        "sierpień",
        "wrzesień",
        "październik",
        "listopad",
        "grudzień",
    ],
    [
        "январь",
        "февраль",
        "март",
        "апрель",
        "май",
        "июнь",
        "июль",
        "август",
        "сентябрь",
        "октябрь",
        "ноябрь",
        "декабрь",
    ],
    [
        "січень",
        "лютий",
        "березень",
        "квітень",
        "травень",
        "червень",
        "липень",
        "серпень",
        "вересень",
        "жовтень",
        "листопад",
        "грудень",
    ],
    [
        "leden",
        "únor",
        "březen",
        "duben",
        "květen",
        "červen",
        "červenec",
        "srpen",
        "září",
        "říjen",
        "listopad",
        "prosinec",
    ],
    [
        "ocak", "şubat", "mart", "nisan", "mayıs", "haziran", "temmuz", "ağustos", "eylül", "ekim",
        "kasım", "aralık",
    ],
];

pub const LANGUAGES: usize = NAMES.len();

pub fn name(language: Language, month: usize) -> &'static str {
    NAMES[language][month]
}

/// The name of a month cut to a number of letters. French cuts June and July
/// after the fourth letter and April after the third.
pub fn short(language: Language, month: usize, letters: usize) -> String {
    const FRENCH: [&str; 12] = [
        "janv", "févr", "mars", "avr", "mai", "juin", "juil", "août", "sept", "oct", "nov", "déc",
    ];
    if language == 2 && letters <= 4 {
        return FRENCH[month].to_owned();
    }
    name(language, month).chars().take(letters).collect()
}

/// The month that a word names in a language, in full or by its first letters.
pub fn find(language: Language, word: &str) -> Option<usize> {
    let letters = word.chars().count();
    let names = &NAMES[language];
    // "Mrz" and "Sept" are no first letters.
    let odd = match (language, word) {
        (0, "sept") => Some(8),
        (1, "mrz") => Some(2),
        (6, "mrt") => Some(2),
        _ => None,
    };
    // Accents are often left out.
    let bare = |c: char| match c {
        'é' | 'è' => 'e',
        'û' | 'ü' => 'u',
        'ä' => 'a',
        'ç' => 'c',
        c => c,
    };
    let same = |name: &str| {
        name.chars()
            .map(bare)
            .zip(word.chars().map(bare))
            .take_while(|(a, b)| a == b)
            .count()
            == letters
    };
    odd.or_else(|| {
        if letters < 3 {
            return None;
        }
        let mut hits = (0..12).filter(|&m| same(names[m]));
        let first = hits.next()?;
        // "jui" is June and July.
        hits.next().is_none().then_some(first)
    })
}
