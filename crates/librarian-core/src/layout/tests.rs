//! Invariants that real documents broke at least once. Each test builds a
//! page from positioned words the way a miner would.
use super::*;

fn word(text: &str, x: f32, baseline: f32, size: f32) -> Word {
    let w = text.chars().count() as f32 * size * 0.5;
    Word {
        text: text.into(),
        bbox: Rect::new(x, baseline - size * 0.7, w, size * 0.7),
        size,
        baseline,
        confidence: 1.0,
        ..Default::default()
    }
}

/// Lay out `texts` as a justified line starting at `x`, quarter-em spaces.
fn line(words: &mut Vec<Word>, texts: &[&str], x: f32, baseline: f32, size: f32) {
    let mut cursor = x;
    for text in texts {
        let w = word(text, cursor, baseline, size);
        cursor = w.bbox.right() + size * 0.25;
        words.push(w);
    }
}

fn page(number: u32, words: Vec<Word>) -> PageInput {
    PageInput {
        number,
        width: 612.0,
        height: 792.0,
        text_chars: 500,
        words,
        ..Default::default()
    }
}

fn document(pages: Vec<PageInput>) -> Document {
    reconstruct(&DocumentInput {
        format: "test".into(),
        fonts: vec![Font::default()],
        pages,
        outline: Vec::new(),
    })
}

fn body_text(document: &Document, page: u32) -> String {
    document
        .elements
        .iter()
        .filter(|e| e.page == page && !e.role.furniture())
        .map(|e| e.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_searchable_scan_uses_its_words_but_not_its_invisible_typeface() {
    let mut scan = Vec::new();
    line(
        &mut scan,
        &["This", "is", "a", "scanned", "paragraph"],
        72.0,
        128.0,
        8.0,
    );
    line(
        &mut scan,
        &["continued", "on", "another", "line."],
        72.0,
        138.0,
        8.0,
    );
    for word in &mut scan {
        word.hidden = true;
        word.origin = Origin::OcrLayer;
    }
    let doc = reconstruct(&DocumentInput {
        fonts: vec![Font {
            name: "Courier".into(),
            mono: true,
            ..Default::default()
        }],
        pages: vec![
            page(1, scan),
            page(2, vec![word("print(42)", 72.0, 128.0, 10.0)]),
        ],
        ..Default::default()
    });
    assert_eq!(doc.stats.body_font_size, 8.0);
    let paragraph = doc
        .elements
        .iter()
        .find(|e| e.role == Role::Paragraph)
        .unwrap();
    assert_eq!(
        paragraph.text,
        "This is a scanned paragraph continued on another line."
    );
    assert!(paragraph.spans.iter().all(|span| !span.code));
    assert!(
        doc.elements
            .iter()
            .any(|e| e.role == Role::Code && e.text == "print(42)")
    );
}

/// Two columns whose baselines do not line up, with one line long enough to
/// poke into the gutter's neighbourhood: each column reads top to bottom, left
/// before right, and nothing is lost or duplicated.
#[test]
fn offset_columns_read_down_each_column() {
    let mut words = Vec::new();
    for row in 0..14 {
        let left: Vec<String> = (0..6).map(|k| format!("l{row}w{k}")).collect();
        let right: Vec<String> = (0..6).map(|k| format!("r{row}w{k}")).collect();
        let left: Vec<&str> = left.iter().map(String::as_str).collect();
        let right: Vec<&str> = right.iter().map(String::as_str).collect();
        line(&mut words, &left, 72.0, 100.0 + row as f32 * 12.0, 10.0);
        // The right column sits on a different baseline grid.
        line(&mut words, &right, 330.0, 104.0 + row as f32 * 12.6, 10.0);
    }
    let document = document(vec![page(1, words)]);
    assert!(document.stats.accounted(), "{:?}", document.stats);
    let text = body_text(&document, 1);
    let left_end = text.find("l13w5").expect("left column present");
    let right_start = text.find("r0w0").expect("right column present");
    assert!(
        left_end < right_start,
        "left column must precede the right: {text}"
    );
    assert!(!document.elements.iter().any(|e| e.role == Role::Table));
}

/// A hyphen at a line end is a compound unless the document shows otherwise.
/// Characters are accounted for either way.
#[test]
fn line_end_hyphens_follow_the_documents_own_vocabulary() {
    let mut words = Vec::new();
    line(
        &mut words,
        &["a", "very", "tight", "four-"],
        72.0,
        100.0,
        10.0,
    );
    line(
        &mut words,
        &["day", "window", "for", "the", "interna-"],
        72.0,
        112.0,
        10.0,
    );
    line(
        &mut words,
        &["tional", "edition", "of", "the", "guide."],
        72.0,
        124.0,
        10.0,
    );
    // Elsewhere the document spells the broken word out in full.
    line(
        &mut words,
        &["An", "international", "audience", "reads", "it."],
        72.0,
        160.0,
        10.0,
    );
    let document = document(vec![page(1, words)]);
    let text = body_text(&document, 1);
    assert!(
        text.contains("four-day"),
        "compound must keep its hyphen: {text}"
    );
    assert!(text.contains("the international edition"), "{text}");
    assert_eq!(document.stats.hyphens_removed, 1);
    assert!(document.stats.accounted(), "{:?}", document.stats);
}

#[test]
fn line_end_hyphens_of_english_text_follow_the_word_lists() {
    let rows: [&[&str]; 4] = [
        &["The", "court", "gave", "an", "evidence-"],
        &["based", "answer", "to", "the", "educa-"],
        &["tional", "question", "about", "the", "Hobo-"],
        &["ken", "and", "caféed", "records", "today."],
    ];
    let mut words = Vec::new();
    for page in 0..6 {
        for (row, texts) in rows.iter().enumerate() {
            let (at, start) = (page * rows.len() + row, words.len());
            line(&mut words, texts, 72.0, 100.0 + 12.0 * at as f32, 10.0);
            for word in &mut words[start..] {
                word.line = at as u32;
            }
        }
    }
    let document = document(vec![page(1, words)]);
    let text = body_text(&document, 1);
    assert!(text.contains("evidence-based answer"), "{text}");
    assert!(text.contains("the educational question"), "{text}");
    assert!(text.contains("Hoboken"), "{text}");
    assert!(document.stats.accounted(), "{:?}", document.stats);
}

/// Borders drawn one cell at a time, with thin spacer bands between rows:
/// the grid must keep its rows and columns instead of merging through the
/// spacers, and two stacked tables must stay separate.
#[test]
fn piecewise_grid_with_spacer_bands_keeps_cells() {
    let xs = [100.0f32, 220.0, 340.0, 460.0];
    let mut rules = Vec::new();
    let mut words = Vec::new();
    let table = |top: f32, rows: usize, tag: &str, rules: &mut Vec<Rect>, words: &mut Vec<Word>| {
        for r in 0..=rows {
            let y = top + r as f32 * 30.0;
            for track in xs.windows(2) {
                rules.push(Rect::new(track[0], y, track[1] - track[0], 0.0));
            }
        }
        for r in 0..rows {
            let y = top + r as f32 * 30.0;
            for x in xs {
                // A 5 pt spacer piece, then the rest of the row's border.
                rules.push(Rect::new(x, y, 0.0, 5.0));
                rules.push(Rect::new(x, y + 5.0, 0.0, 25.0));
            }
            for (c, x) in xs.iter().take(3).enumerate() {
                words.push(word(&format!("{tag}{r}{c}"), x + 6.0, y + 20.0, 10.0));
            }
        }
    };
    table(100.0, 4, "a", &mut rules, &mut words);
    table(300.0, 3, "b", &mut rules, &mut words);
    let mut input = page(1, words);
    input.rules = rules;
    let document = document(vec![input]);
    let tables: Vec<&Element> = document
        .elements
        .iter()
        .filter(|e| e.role == Role::Table)
        .collect();
    assert_eq!(tables.len(), 2, "stacked tables stay separate");
    assert_eq!((tables[0].rows, tables[0].cols), (4, 3));
    assert_eq!((tables[1].rows, tables[1].cols), (3, 3));
    assert!(
        tables[0]
            .cells
            .iter()
            .all(|c| c.rowspan == 1 && c.colspan == 1)
    );
    assert_eq!(tables[0].cells[4].text, "a11");
    assert!(document.stats.accounted());
}

/// A specification table as brochures draw it: rows are marked only by column
/// borders drawn one row at a time, the label column is far wider than the
/// rest, the header band has no top line, and a dimensioned drawing sits just
/// above. Every row keeps its own label, and the drawing stays out of the grid.
#[test]
fn rows_marked_only_by_broken_borders_keep_a_wide_label_column() {
    let xs = [40.0f32, 240.0, 290.0, 340.0, 390.0];
    let (top, pitch, rows) = (200.0f32, 14.0f32, 6usize);
    let mut rules = Vec::new();
    let mut words = Vec::new();
    for r in 0..rows {
        let y = top + r as f32 * pitch;
        for x in xs {
            rules.push(Rect::new(x, y, 0.0, pitch));
        }
        words.push(word(&format!("label{r}"), 46.0, y + 10.0, 8.0));
        for (c, x) in xs[1..4].iter().enumerate() {
            words.push(word(&format!("v{r}{c}"), x + 6.0, y + 10.0, 8.0));
        }
    }
    // Lines under the header row and under the last row only.
    for y in [top + pitch, top + rows as f32 * pitch] {
        rules.push(Rect::new(40.0, y, 350.0, 0.0));
    }
    // Dimension lines of a drawing above, drawn in pieces that break at the
    // same positions as the table's columns.
    for y in [150.0f32, 170.0] {
        rules.push(Rect::new(200.0, y, 40.0, 0.0));
        rules.push(Rect::new(240.0, y, 50.0, 0.0));
    }
    let mut input = page(1, words);
    input.rules = rules;
    let document = document(vec![input]);
    let tables: Vec<&Element> = document
        .elements
        .iter()
        .filter(|e| e.role == Role::Table)
        .collect();
    assert_eq!(tables.len(), 1);
    let table = tables[0];
    assert_eq!((table.rows, table.cols), (rows as u32, 4));
    assert!(table.cells.iter().all(|c| c.rowspan == 1 && c.colspan == 1));
    assert!(
        table.bbox.y >= top - 3.0,
        "the drawing is not part of the grid"
    );
    let row3: Vec<&str> = table
        .cells
        .iter()
        .filter(|c| c.row == 3)
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(row3, ["label3", "v30", "v31", "v32"]);
    assert!(document.stats.accounted());
}

/// Text placed outside the page box, drawn invisibly, or rotated stays in the
/// model but never enters the reading text.
#[test]
fn text_off_the_page_is_kept_out_of_the_reading_flow() {
    let mut words = Vec::new();
    line(
        &mut words,
        &["Visible", "body", "text", "here."],
        72.0,
        100.0,
        10.0,
    );
    line(
        &mut words,
        &["offpage", "spread", "text"],
        -400.0,
        100.0,
        10.0,
    );
    let mut hidden = word("invisible", 72.0, 130.0, 10.0);
    hidden.hidden = true;
    words.push(hidden);
    let mut stamp = word("stamp", 20.0, 400.0, 10.0);
    stamp.rotated = true;
    words.push(stamp);
    let document = document(vec![page(1, words)]);
    let text = body_text(&document, 1);
    assert_eq!(text, "Visible body text here.");
    assert!(document.stats.accounted());
    assert!(markdown(&document, RenderOptions::default()).trim() == "Visible body text here.");
}

#[test]
fn a_display_slot_can_have_several_printed_headings_but_only_one_data_origin() {
    let sheets = |head: [&str; 4]| {
        (1..=3)
            .map(|number| {
                let mut words = Vec::new();
                let mut rules = Vec::new();
                let x = [38., 185., 300., 435., 565.];
                words.push(word("Station report", 37., 15., 8.));
                for r in 0..=32 {
                    let y = 53. + r as f32 * 21.;
                    rules.push(Rect::new(x[0], y, x[4] - x[0], 0.));
                    if r < 32 {
                        let id = format!("Part-{number}{r:02}");
                        let fields = if r == 0 {
                            head
                        } else {
                            [id.as_str(), "17", "17", "0"]
                        };
                        for (i, value) in fields.iter().enumerate() {
                            words.push(word(value, x[i] + 5., y + 14., 10.));
                        }
                    }
                }
                for edge in x {
                    rules.push(Rect::new(edge, 53., 0., 672.));
                }
                let mut input = page(number, words);
                input.rules = rules;
                input
            })
            .collect()
    };
    let doc = document(sheets(["Part", "Value", "Value", "Delta"]));
    assert!(doc.stats.accounted());
    let with_titles = markdown(
        &doc,
        RenderOptions {
            furniture: true,
            ..RenderOptions::plain()
        },
    );
    assert_eq!(with_titles.matches("Station report").count(), 3);
    let mut map = Vec::new();
    let body = markdown_with_locations(&doc, RenderOptions::default(), |_, _| {}, Some(&mut map));
    assert_eq!(map.len(), 1, "{body}");
    let printed = |row| {
        map[0]
            .slots
            .iter()
            .filter(|s| s.row == row && s.column == 2)
            .map(|s| {
                let e = doc.source_element(s.element).unwrap();
                let c = &e.cells[s.cell as usize];
                (e.page, c.row, c.col)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(printed(0), [(1, 0, 2), (2, 0, 2), (3, 0, 2)]);
    assert_eq!(printed(33), [(2, 2, 2)]);
    let ledger = document(sheets(["Cash", "17", "17", "0"]));
    let rows = markdown(&ledger, RenderOptions::default());
    assert_eq!(rows.matches("Cash").count(), 3);
}

#[test]
fn aligned_schedules_keep_their_own_units_and_measurements() {
    let mut input = page(1, Vec::new());
    for (y, unit) in [(200.0, "(kg)"), (320.0, "(lbs)")] {
        for row in [y, y + 14., y + 70.] {
            for (x, w) in [(40., 200.), (240., 90.), (330., 90.)] {
                input.rules.push(Rect::new(x, row, w, 0.));
            }
        }
        for x in [240., 330.] {
            for (top, h) in [(y, 14.), (y + 14., 14.), (y + 28., 42.)] {
                input.rules.push(Rect::new(x, top, 0., h));
            }
        }
        for (n, row) in [
            ["Item", "West", "East"],
            ["", unit, unit],
            ["Food", "10", "20"],
            ["Water", "11", "21"],
            ["Salt", "12", "22"],
        ]
        .into_iter()
        .enumerate()
        {
            for (x, t) in [44., 244., 334.].into_iter().zip(row) {
                if !t.is_empty() {
                    input.words.push(word(t, x, y + 14. * n as f32 + 10., 8.));
                }
            }
        }
    }
    let document = document(vec![input]);
    let tables: Vec<_> = document
        .elements
        .iter()
        .filter(|e| e.role == Role::Table)
        .collect();
    assert_eq!(tables.len(), 2);
    for (table, unit) in tables.into_iter().zip(["(kg)", "(lbs)"]) {
        assert_eq!((table.rows, table.cols), (5, 3));
        assert!(table.text.contains(unit));
        assert!(
            table
                .cells
                .iter()
                .any(|c| c.row == 1 && c.col == 0 && c.rowspan == 1 && c.words.is_empty())
        );
    }
}

#[test]
fn a_page_that_could_not_be_opened_is_reported_and_marked() {
    let mut text = Vec::new();
    line(
        &mut text,
        &["Rent", "is", "due", "monthly."],
        72.0,
        90.0,
        11.0,
    );
    let lost = PageInput {
        unopened: true,
        ..page(1, Vec::new())
    };
    let document = document(vec![lost, page(2, text)]);
    assert_eq!(document.routing[0].tier, Tier::Review);
    assert!(document.routing[0].reasons[0].contains("could not be opened"));
    assert_eq!(
        markdown(&document, RenderOptions::default()),
        "<!-- picture: page 1, x 0 y 0 w 612 h 792 -->\n\nRent is due monthly.\n"
    );
}

#[test]
fn a_captioned_form_keeps_the_empty_response_column() {
    let read = |caption: &str| {
        let mut words = vec![];
        line(&mut words, &[caption, "4.", "Inventory"], 50., 58., 10.);
        for (name, x) in [("Item", 54.), ("Inspection", 100.), ("notes", 153.)] {
            let mut label = word(name, x, 90., 10.);
            label.font = 1;
            words.push(label);
        }
        for (r, name) in ["Pump", "Hose", "Filter", "Valve"].iter().enumerate() {
            words.push(word(name, 54., 110. + r as f32 * 20., 10.));
        }
        let mut input = page(1, words);
        input.rules = vec![
            Rect::new(50., 75., 132., 0.),
            Rect::new(50., 180., 132., 0.),
        ];
        reconstruct(&DocumentInput {
            format: "test".into(),
            pages: vec![input],
            outline: vec![],
            fonts: vec![
                Font::default(),
                Font {
                    bold: true,
                    ..Font::default()
                },
            ],
        })
    };
    let form = read("Table");
    assert!(form.stats.accounted());
    let table = form
        .elements
        .iter()
        .find(|e| e.role == Role::Table)
        .unwrap();
    assert_eq!((table.rows, table.cols), (5, 2));
    assert_eq!(table.cells[1].text, "Inspection notes");
    assert!(
        table
            .cells
            .iter()
            .skip(3)
            .step_by(2)
            .all(|c| c.text.is_empty())
    );
    let diagram = read("Figure");
    assert!(diagram.stats.accounted());
    assert!(diagram.elements.iter().all(|e| e.role != Role::Table));
}

#[test]
fn group_heading_preserves_adjacent_spans_in_an_open_grid() {
    // Vertical rules were drawn in two pieces, even beside the cells
    // that span the header. The outside columns have no outer borders.
    let mut input = page(1, vec![]);
    for y in [100., 140., 160.] {
        input.rules.push(Rect::new(100., y, 400., 0.));
    }
    for x in [200., 400.] {
        input.rules.push(Rect::new(x, 100., 0., 20.));
        input.rules.push(Rect::new(x, 120., 0., 40.));
    }
    input.rules.push(Rect::new(300., 120., 0., 40.));
    input.rules.push(Rect::new(200., 120., 200., 0.));
    let grids = lattice::grids(&input, &[]);
    assert_eq!(grids.len(), 1);
    let grid = &grids[0];
    assert_eq!((grid.rows, grid.cols), (3, 4));
    let header = |grid: &lattice::Grid| {
        grid.cells
            .iter()
            .filter(|cell| cell.row == 0)
            .map(|cell| (cell.col, cell.colspan, cell.rowspan))
            .collect::<Vec<_>>()
    };
    assert_eq!(header(grid), [(0, 1, 2), (1, 2, 1), (3, 1, 2)]);
    // A full-width horizontal separator splits the side columns too.
    *input.rules.last_mut().unwrap() = Rect::new(100., 120., 400., 0.);
    let grids = lattice::grids(&input, &[]);
    assert_eq!(header(&grids[0]), [(0, 1, 1), (1, 2, 1), (3, 1, 1)]);
}

#[test]
fn a_group_can_take_two_separate_bands_on_one_line() {
    use super::finder::Sheet;
    use super::text::{Ctx, DocStats};
    let page = page(
        1,
        vec![
            word("Grouped figures", 40., 72., 10.),
            word("Qty", 40., 91., 10.),
            word("Cost", 92., 91., 10.),
        ],
    );
    let stats = DocStats::measure(std::iter::once(&page));
    let ctx = Ctx {
        page: &page,
        fonts: &[],
        stats: &stats,
    };
    let sheet = Sheet::cut(&ctx, &[true; 3]);
    let fields = sheet.fields(
        &page,
        &[],
        &[1.; 3],
        |_| false,
        |joint| {
            if joint.above.y == joint.below.y {
                // No lines are skipped when two bands share a baseline.
                assert_eq!(joint.traits[4], 0.);
            }
            true
        },
    );
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].words, 3);
}
