//! The words that open a numbered caption or a source note, in the languages
//! that documents are most often written in.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Label {
    Table,
    Figure,
    Other,
}

const TABLE: &[&str] = &[
    "table",
    "tab",
    "tabelle",
    "tabela",
    "tabla",
    "tableau",
    "tabella",
    "tabel",
    "tabell",
    "taulukko",
    "tablo",
    "táblázat",
    "tabulka",
    "tabuľka",
    "tabelul",
    "tablica",
    "cuadro",
    "quadro",
    "bảng",
    "таблица",
    "табл",
    "таблиця",
    "табела",
    "πίνακας",
    "جدول",
    "טבלה",
    "ตาราง",
    "ตารางที่",
    "表",
    "표",
];
const FIGURE: &[&str] = &[
    "figure",
    "fig",
    "figura",
    "figuur",
    "figur",
    "abbildung",
    "abb",
    "kuva",
    "kuvio",
    "şekil",
    "rysunek",
    "rys",
    "obrázek",
    "obrázok",
    "obr",
    "ábra",
    "slika",
    "gambar",
    "hình",
    "gráfico",
    "gráfica",
    "grafico",
    "graphique",
    "grafik",
    "diagramm",
    "wykres",
    "graf",
    "рисунок",
    "рис",
    "фигура",
    "фиг",
    "слика",
    "εικόνα",
    "σχήμα",
    "شكل",
    "איור",
    "ภาพที่",
    "รูปที่",
    "図",
    "图",
    "圖",
    "그림",
];
const OTHER: &[&str] = &[
    "chart",
    "exhibit",
    "image",
    "plate",
    "scheme",
    "listing",
    "algorithm",
    "schema",
    "schéma",
];
const SOURCE: &[&str] = &[
    "source",
    "sources",
    "quelle",
    "quellen",
    "fuente",
    "fuentes",
    "fonte",
    "fontes",
    "fonti",
    "bron",
    "sumber",
    "źródło",
    "kaynak",
    "lähde",
    "källa",
    "kilde",
    "zdroj",
    "forrás",
    "sursa",
    "nguồn",
    "источник",
    "джерело",
    "източник",
    "πηγή",
    "المصدر",
    "ที่มา",
    "出典",
    "資料",
    "資料來源",
    "资料来源",
    "数据来源",
    "來源",
    "来源",
    "자료",
];

/// What a word names when it opens a caption, and what is left of it: Chinese,
/// Japanese and Korean print the number without a blank.
pub(crate) fn label(word: &str) -> Option<(Label, &str)> {
    let end = word
        .char_indices()
        .find(|(_, c)| !c.is_alphabetic() && !is_mark(*c))
        .map_or(word.len(), |(at, _)| at);
    let (name, rest) = word.split_at(end);
    let name = name.to_lowercase();
    let kind = if TABLE.contains(&name.as_str()) {
        Label::Table
    } else if FIGURE.contains(&name.as_str()) {
        Label::Figure
    } else if OTHER.contains(&name.as_str()) {
        Label::Other
    } else {
        return None;
    };
    Some((kind, rest))
}

/// Vowel signs and tone marks belong to the letter before them.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{900}'..='\u{97f}' | '\u{e31}'..='\u{e4e}')
}

/// A number, a letter with a number, or a Roman numeral.
pub(crate) fn number(text: &str) -> bool {
    // "(see Figure 8)": the bracket was opened before the label.
    if text.ends_with(')') && !text.starts_with('(') {
        return false;
    }
    let body = text.trim_matches(['.', ':', '(', ')']);
    let digits = body.chars().any(|c| c.is_ascii_digit());
    let roman = !body.is_empty() && body.chars().all(|c| "IVXLC".contains(c));
    body.chars().count() <= 7
        && (digits
            && body
                .chars()
                .all(|c| c.is_alphanumeric() || ".-–".contains(c))
            || roman)
}

/// "Source: ...": the label, then a colon that may stand apart.
pub(crate) fn source(text: &str) -> bool {
    text.split_once([':', '：']).is_some_and(|(label, _)| {
        let label = label.trim().to_lowercase();
        SOURCE.contains(&label.as_str())
    })
}
