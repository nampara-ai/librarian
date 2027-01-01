use librarian_core::layout::{DocumentInput, Origin, Word};

fn operator(c: char) -> Option<char> {
    Some(match c {
        '¼' => '=',
        'þ' => '+',
        'ð' => '(',
        'Þ' => ')',
        '½' => '[',
        _ => return None,
    })
}

fn native(word: &Word) -> bool {
    word.origin == Origin::Native && !word.hidden && word.excluded.is_none()
}

#[derive(Default, Clone)]
struct Tally {
    signs: usize,
    brackets: usize,
    other: usize,
}

fn mathematical(input: &DocumentInput) -> bool {
    let mut fonts = vec![Tally::default(); input.fonts.len()];
    for word in input
        .pages
        .iter()
        .flat_map(|p| &p.words)
        .filter(|w| native(w))
    {
        let Some(tally) = fonts.get_mut(word.font as usize) else {
            continue;
        };
        let signs = word.text.chars().filter(|c| operator(*c).is_some()).count();
        let written = word
            .text
            .chars()
            .any(|c| c.is_alphanumeric() && operator(c).is_none());
        if !written {
            tally.signs += signs;
            tally.brackets += word.text.chars().filter(|c| "þðÞ".contains(*c)).count();
        }
        tally.other += usize::from(written && signs == 0);
    }
    fonts
        .iter()
        .any(|tally| tally.signs >= 3 && tally.brackets > 0 && tally.other == 0)
}

fn spelled(input: &DocumentInput) -> bool {
    let mut words = input.pages.iter().flat_map(|p| &p.words);
    words.any(|word| {
        let letters = word.text.trim_matches(|c: char| !c.is_alphanumeric());
        native(word)
            && letters.contains(['þ', 'ð', 'Þ'])
            && letters.chars().count() >= 4
            && letters.chars().all(char::is_alphabetic)
    })
}

fn rewrite(word: &mut Word) {
    let mut text = String::with_capacity(word.text.len());
    let mut moved = Vec::with_capacity(word.text.len() + 1);
    for c in word.text.chars() {
        moved.resize(moved.len() + c.len_utf8(), text.len() as u32);
        text.push(operator(c).unwrap_or(c));
    }
    moved.push(text.len() as u32);
    for d in &mut word.tabular_digits {
        d.byte = moved[d.byte as usize];
    }
    for run in &mut word.scripts {
        run.start = moved[run.start as usize];
        run.end = moved[run.end as usize];
    }
    word.superscript_start = word.superscript_start.map(|at| moved[at as usize]);
    word.text = text;
}

pub fn restore(input: &mut DocumentInput) {
    if !mathematical(input) || spelled(input) {
        return;
    }
    for word in input.pages.iter_mut().flat_map(|p| &mut p.words) {
        // Evidence from a math font elsewhere on the page does not
        // override a measured currency word or a printed revision. Both
        // carry byte offsets into this exact reading.
        if native(word)
            && word.currency_signs.is_empty()
            && word.marks.strike_shape.is_none()
            && word.text.contains(|c| operator(c).is_some())
        {
            rewrite(word);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::restore;
    use librarian_core::layout::{DocumentInput, Font, PageInput, ScriptRun, Word};

    fn word(text: &str, font: u32) -> Word {
        Word {
            text: text.into(),
            font,
            ..Default::default()
        }
    }

    fn document(words: Vec<Word>) -> DocumentInput {
        DocumentInput {
            fonts: vec![Font::default(); 2],
            pages: vec![PageInput {
                words,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn signs_are_restored_only_where_a_mathematical_font_is_evident() {
        let mut raised = word("Skþ1", 0);
        raised.scripts = vec![ScriptRun {
            start: 2,
            end: 5,
            lowered: true,
        }];
        let signs = |more: Word| document(vec![word("¼", 1), word("ðÞ", 1), raised.clone(), more]);

        let mut formula = signs(word("m", 0));
        restore(&mut formula);
        let words = &formula.pages[0].words;
        assert_eq!(words[1].text, "()");
        let run = &words[2].scripts[0];
        assert_eq!(&words[2].text[run.start as usize..run.end as usize], "+1");

        for untouched in [signs(word("maður", 0)), signs(word("inch", 1))] {
            let mut input = untouched.clone();
            restore(&mut input);
            assert_eq!(input.pages[0].words[0].text, "¼");
        }
        let mut recipe = document(vec![word("¼", 1), word("½", 1), word("½", 1)]);
        restore(&mut recipe);
        assert_eq!(recipe.pages[0].words[0].text, "¼");
    }
}
