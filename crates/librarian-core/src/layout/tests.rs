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
fn title_stack_keeps_identifiers_separate_and_wrapped_prose_together() {
    let mut words = vec![];
    line(&mut words, &["County", "Records"], 72., 80., 12.);
    line(&mut words, &["CR-52867-AB"], 72., 95., 12.);
    line(&mut words, &["CA-83923-AB"], 72., 110., 12.);
    line(&mut words, &["Impacts", "of", "building"], 72., 160., 12.);
    line(&mut words, &["on", "the", "local"], 72., 175., 12.);
    line(&mut words, &["environment"], 72., 190., 12.);
    let input = page(1, words);
    let fonts = [Font {
        bold: true,
        ..Default::default()
    }];
    let stats = text::DocStats::measure(std::iter::once(&input));
    let ctx = text::Ctx {
        page: &input,
        fonts: &fonts,
        stats: &stats,
    };
    let ids = (0..input.words.len() as u32).collect::<Vec<_>>();
    let blocks = blocks::flow_blocks(&ctx, &ids);
    assert_eq!(
        blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>(),
        [
            "County Records",
            "CR-52867-AB",
            "CA-83923-AB",
            "Impacts of building on the local environment"
        ]
    );
}

#[test]
fn cell_values_keep_native_emphasis_and_deletions_across_ocr_boundaries() {
    let mut words = Vec::new();
    line(&mut words, &["Net", "945.30", "1,125.40"], 72., 80., 10.);
    words[0].font = 1;
    words[1].hidden = true;
    words[1].ink_font = Some(2);
    words[1].marks.strikeout = true;
    words[2].origin = Origin::Ocr;
    words[2].font = 2;
    let input = page(1, words);
    let fonts = [
        Font::default(),
        Font {
            bold: true,
            ..Default::default()
        },
        Font {
            name: "ocr-bold-italic".into(),
            bold: true,
            italic: true,
            mono: false,
        },
    ];
    let stats = text::DocStats::measure(std::iter::once(&input));
    let ctx = text::Ctx {
        page: &input,
        fonts: &fonts,
        stats: &stats,
    };
    let ids = [0, 1, 2];
    let cell = blocks::cell_text(&ctx, &ids);
    assert_eq!(cell.text, "Net 945.30 1,125.40");
    let [label, deleted] = cell.spans.as_slice() else {
        panic!("unexpected cell spans")
    };
    assert!(label.bold && label.end == 3);
    assert!(deleted.strikeout && !deleted.bold && !deleted.italic);
    assert_eq!(
        &cell.text[deleted.start as usize..deleted.end as usize],
        "945.30"
    );
    let line = text::Line::build(&ctx, ids.to_vec());
    let prose = text::compose(&ctx, &[&line], text::Join::Flow);
    assert!(
        prose
            .spans
            .iter()
            .any(|s| s.strikeout && s.bold && s.italic)
    );
    assert!(prose.spans.last().unwrap().italic);
}

#[test]
fn cjk_ordinals_retain_their_numeric_font_and_do_not_join_distant_words() {
    let mut words = vec![];
    line(&mut words, &["第", "12", "章"], 72., 80., 10.);
    words[1].font = 1;
    line(&mut words, &["第", "12", "章"], 72., 100., 10.);
    words[4].bbox.x += 48.;
    words[5].bbox.x += 48.;
    let input = page(1, words);
    let fonts = [
        Font::default(),
        Font {
            bold: true,
            ..Default::default()
        },
    ];
    let stats = text::DocStats::measure(std::iter::once(&input));
    let ctx = text::Ctx {
        page: &input,
        fonts: &fonts,
        stats: &stats,
    };
    let first = text::Line::build(&ctx, vec![0, 1, 2]);
    let second = text::Line::build(&ctx, vec![3, 4, 5]);
    let out = text::compose(&ctx, &[&first, &second], text::Join::Lines);
    assert_eq!(out.text, "第12章\n第 12 章");
    assert!(out.spans[0].bold);
    assert_eq!((out.spans[0].start, out.spans[0].end), (3, 5));
}

#[test]
fn isolated_scan_labels_need_real_space_and_an_introduced_paragraph() {
    let item = |text: &str, y: f32| {
        serde_json::from_value::<Element>(serde_json::json!({
            "id":text,"page":1,"role":"paragraph","text":text,"bbox":{"x":40,"y":y,"w":120,"h":8},
            "order":0,"font_size":10,"origin":"ocr_layer","confidence":1.0
        }))
        .unwrap()
    };
    let mut group = [
        item("Leave two signed copies at the front desk.", 15.0),
        item("RETURN ADDRESS", 43.0),
        item("Mail the sealed envelope to the county office.", 68.0),
    ];
    let mut prose = group.clone();
    prose[1].bbox.y = 27.0;
    outline::grade(&mut prose, 1, false);
    assert_eq!(prose[1].role, Role::Paragraph);
    outline::grade(&mut group, 1, false);
    assert_eq!(group[1].role, Role::Heading);
    assert!(group[1].spans.is_empty());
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
fn a_repeated_series_resolves_an_ambiguous_centered_title() {
    // An existing grid split the right-hand title and retained the left.
    let mut input = page(
        1,
        vec![
            word("Forecast", 220., 70., 10.),
            word("Actual", 390., 70., 10.),
            word("costs", 424., 70., 10.),
        ],
    );
    let mut cells = vec![];
    let mut push = |row, col, colspan, words: Vec<u32>| {
        cells.push(tables::TableCell {
            row,
            col,
            colspan,
            words,
            rowspan: 1,
            header: row < 2,
            rect: Rect::default(),
        });
    };
    push(0, 0, 1, vec![]);
    push(0, 1, 3, vec![0]);
    push(0, 4, 1, vec![1]);
    push(0, 5, 2, vec![2]);
    for (r, fields) in [
        ["Site", "Net", "Tax", "Due", "Net", "Tax", "Due"],
        ["River", "86", "12", "98", "83", "11", "94"],
        ["Brook", "74", "18", "92", "90", "15", "105"],
    ]
    .iter()
    .enumerate()
    {
        for (c, x) in [60., 180., 240., 300., 360., 420., 480.]
            .into_iter()
            .enumerate()
        {
            push(1 + r as u32, c as u32, 1, vec![input.words.len() as u32]);
            input
                .words
                .push(word(fields[c], x - 7.5, 90. + 20. * r as f32, 10.));
        }
    }
    let source = tables::TableNode {
        rows: 4,
        cols: 7,
        cells,
        bbox: Rect::default(),
        ruled: false,
        modelled: false,
        confidence: 0.8,
    };
    let read = |input: &PageInput| {
        let stats = text::DocStats::measure(std::iter::once(input));
        let ctx = text::Ctx {
            page: input,
            fonts: &[],
            stats: &stats,
        };
        let mut table = source.clone();
        tables::tiers::restore(&ctx, &mut table);
        table
    };
    let repaired = read(&input);
    let title = &repaired.cells[2];
    assert_eq!((title.col, title.colspan), (4, 3));
    assert_eq!(title.words, [1, 2]);
    assert!(repaired.words().eq(source.words()));
    let records = |t: &tables::TableNode| {
        t.cells
            .iter()
            .filter(|c| c.row > 0)
            .map(|c| (c.row, c.col, c.header, c.words.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(records(&repaired), records(&source));

    // Each title is also centered over one child. A different sequence
    // leaves a plausible reading with singleton headings and blanks.
    let mut ambiguous = input.clone();
    ambiguous
        .words
        .iter_mut()
        .rev()
        .find(|w| w.text == "Due")
        .unwrap()
        .text = "Fee".into();
    assert_eq!(read(&ambiguous).cells[2].colspan, 1);

    input.rules.push(Rect::new(422., 58., 0., 17.));
    assert_eq!(read(&input).cells[2].colspan, 1);
}

#[test]
fn centered_groups_keep_sparse_amounts_under_their_printed_labels() {
    let mut input = page(
        1,
        vec![
            word("Billed", 255., 74., 10.),
            word("Received", 430., 74., 10.),
        ],
    );
    for (x, label) in [
        (48., "Work"),
        (210., "Fees"),
        (300., "Costs"),
        (390., "Fees"),
        (480., "Costs"),
    ] {
        input.words.push(word(label, x, 94., 10.));
    }
    for (i, row) in [
        ["Survey", "105", "200", "100", "150"],
        ["Paving", "205", "", "125", ""],
        ["Repairs", "305", "400", "225", "175"],
    ]
    .into_iter()
    .enumerate()
    {
        for (x, label) in [48., 235., 325., 415., 505.].into_iter().zip(row) {
            if !label.is_empty() {
                input.words.push(word(label, x, 114. + 20. * i as f32, 10.));
            }
        }
    }
    for y in [60., 80., 100., 120., 140., 160.] {
        input.rules.push(Rect::new(40., y, 500., 0.));
    }
    let parsed = document(vec![input.clone()]);
    assert!(parsed.stats.accounted());
    let table = parsed
        .elements
        .iter()
        .find(|e| e.role == Role::Table)
        .unwrap();
    let cell = |r, c| {
        table
            .cells
            .iter()
            .find(|e| e.row == r && e.col == c)
            .unwrap()
    };
    assert_eq!((table.rows, table.cols), (5, 5));
    for (col, label) in [(1, "Billed"), (3, "Received")] {
        let group = cell(0, col);
        assert_eq!((group.text.as_str(), group.colspan), (label, 2));
        assert!(group.header && cell(1, col).header);
    }
    assert!(cell(3, 2).words.is_empty() && cell(3, 4).words.is_empty());
    assert_eq!(cell(3, 3).text, "125");

    let accepted = |page: &PageInput| {
        let stats = text::DocStats::measure(std::iter::once(page));
        let ctx = text::Ctx {
            page,
            fonts: &[],
            stats: &stats,
        };
        let grid = lattice::grids(page, &[]).pop().unwrap();
        tables::measured(&ctx, &grid, &vec![true; page.words.len()]).is_some()
    };
    assert!(accepted(&input));
    // A sign on a separate baseline must not disappear into the label.
    let mut detached = input.clone();
    detached.words.push(word("-", 176., 117., 10.));
    assert!(!accepted(&detached));

    // A repeated sequence beneath both titles can identify periods
    // even if the corner above the row labels is empty.
    let mut periods = input.clone();
    periods.words.retain(|w| w.text != "Work");
    for w in &mut periods.words {
        match w.text.as_str() {
            "Fees" => w.text = "2024".into(),
            "Costs" => w.text = "2025".into(),
            _ => {}
        }
    }
    let parsed = document(vec![periods]);
    let cells = &parsed
        .elements
        .iter()
        .find(|e| e.role == Role::Table)
        .unwrap()
        .cells;
    assert!(
        cells
            .iter()
            .any(|c| c.header && c.row == 1 && c.col == 0 && c.words.is_empty())
    );
    assert!(
        cells
            .iter()
            .any(|c| c.header && c.row == 1 && c.col == 3 && c.text == "2024")
    );
    assert!(
        cells
            .iter()
            .any(|c| !c.header && c.col == 3 && c.text == "125")
    );

    // A first record of four-digit amounts cannot establish a header.
    let mut amounts = input.clone();
    for w in &mut amounts.words {
        if w.text == "Fees" || w.text == "Costs" {
            w.text = "2025".into();
        }
    }
    assert!(!accepted(&amounts));

    // An amount between tracks has no stable owner.
    let amount = input.words.iter_mut().find(|w| w.text == "125").unwrap();
    amount.bbox.x = 367.;
    assert!(!accepted(&input));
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

/// Lines with the same column structure can either be one group title
/// or the first words of two labels. The ink resolves the ambiguity.
#[test]
fn wrapped_column_names_keep_their_words_and_the_existing_body() {
    use super::tables::{TableCell, TableNode, columns};
    use super::text::{Ctx, DocStats};
    for split in [false, true] {
        let mut words = vec![
            word("West", 90., 72., 10.),
            word("East", if split { 290. } else { 113. }, 72., 10.),
        ];
        let mut cells = vec![TableCell {
            row: 0,
            col: 0,
            rowspan: 1,
            colspan: 6,
            header: true,
            words: vec![0, 1],
            rect: words[0].bbox.union(&words[1].bbox),
        }];
        for (row, texts) in [
            ["Cost", "Tax", "Fee", "Rate", "Cost", "Total"],
            ["30", "4", "1", "8", "22", "65"],
        ]
        .iter()
        .enumerate()
        {
            for (column, text) in texts.iter().enumerate() {
                let w = word(text, 90. + 50. * column as f32, 82. + 12. * row as f32, 10.);
                cells.push(TableCell {
                    row: row as u32 + 1,
                    col: column as u32,
                    colspan: 1,
                    rowspan: 1,
                    header: row == 0,
                    words: vec![words.len() as u32],
                    rect: w.bbox,
                });
                words.push(w);
            }
        }
        let page = page(1, words);
        let stats = DocStats::measure(std::iter::once(&page));
        let ctx = Ctx {
            page: &page,
            fonts: &[],
            stats: &stats,
        };
        let mut table = TableNode {
            rows: 3,
            cols: 6,
            cells,
            bbox: Rect::new(85., 62., 290., 38.),
            ruled: false,
            modelled: false,
            confidence: 1.,
        };
        columns::regroup(&ctx, &mut table);
        let mut ids: Vec<_> = table.words().collect();
        ids.sort_unstable();
        assert_eq!(ids, (0..14).collect::<Vec<_>>());
        assert_eq!(table.rows, if split { 2 } else { 3 });
        if split {
            assert_eq!(table.cells[0].words, [0, 2]);
            assert_eq!(table.cells[4].words, [1, 6]);
        } else {
            assert_eq!(table.cells[0].colspan, 6);
        }
        assert_eq!(table.cells.iter().filter(|c| !c.header).count(), 6);
    }
}

fn layout_context<R>(input: &PageInput, check: impl FnOnce(&text::Ctx, &[bool]) -> R) -> R {
    let stats = text::DocStats::measure(std::iter::once(input));
    let ctx = text::Ctx {
        page: input,
        fonts: &[],
        stats: &stats,
    };
    check(&ctx, &vec![true; input.words.len()])
}

#[test]
fn scan_reunites_columns_around_a_wrapped_label_and_respects_separators() {
    // The reader visited whole columns. The values in the second record
    // are centered vertically beside the two lines of the label.
    let mut input = page(1, vec![]);
    for (x, column) in [
        (45., ["Clinic", "East", "Upper", "West", "South"]),
        (215., ["Visits", "18", "24", "36", "31"]),
        (310., ["New", "11", "", "12", "15"]),
        (400., ["Repeat", "07", "24", "24", "16"]),
    ] {
        for (i, s) in column.into_iter().enumerate() {
            if s.is_empty() {
                continue;
            }
            let mut y = 70. + i as f32 * 24.;
            if x == 45. && i == 2 {
                y -= 6.;
                input.words.push(word(s, x, y, 10.));
                input.words.push(word("Valley", x, y + 12., 10.));
            } else {
                input.words.push(word(s, x, y, 10.));
            }
        }
    }
    for w in &mut input.words {
        w.origin = Origin::Ocr;
    }
    let doc = document(vec![input.clone()]);
    assert!(doc.stats.accounted());
    let table = doc.elements.iter().find(|e| e.role == Role::Table).unwrap();
    assert_eq!((table.rows, table.cols), (5, 4));
    let cell = |r, c| {
        table
            .cells
            .iter()
            .find(|e| e.row == r && e.col == c)
            .unwrap()
    };
    assert_eq!(cell(2, 0).text, "Upper Valley");
    assert!(cell(2, 2).words.is_empty());
    assert_eq!(cell(2, 3).text, "24");
    assert_eq!(cell(3, 2).text, "12");

    let accepts = |page: &PageInput| {
        layout_context(page, |ctx, free| tables::scan::records(ctx, free).is_some())
    };
    assert!(accepts(&input));

    // Reverse the OCR traversal on a sloped scan. The same segments
    // give the same slope in either direction.
    let mut sloped = input.clone();
    sloped
        .words
        .sort_by(|a, b| a.baseline.total_cmp(&b.baseline));
    for w in &mut sloped.words {
        let rise = 0.03 * w.bbox.cx();
        w.baseline += rise;
        w.bbox.y += rise;
    }
    assert!(accepts(&sloped));
    sloped.words.reverse();
    assert!(accepts(&sloped));

    let mut signed = input.clone();
    signed.words.push(Word {
        origin: Origin::Ocr,
        ..word("-", 199., 118., 10.)
    });
    assert!(!accepts(&signed));
    input.rules.push(Rect::new(35., 112., 430., 0.5));
    assert!(!accepts(&input));
}

#[test]
fn independent_scan_columns_keep_holes_and_decline_disputed_owners() {
    // No value column contains all eight records. One OCR reading has
    // letters and another sits above the baseline of its neighbors.
    let mut input = page(1, vec![]);
    let ocr = |s: &str, x, y| Word {
        origin: Origin::Ocr,
        ..word(s, x, y, 10.)
    };
    for (x, column) in [
        (
            45.,
            [
                "Area", "East", "North", "Port", "Park", "West", "Hill", "South", "Bay",
            ],
        ),
        (215., ["Filed", "", "23", "37", "45", "", "68", "72", "86"]),
        (310., ["Open", "16", "", "38", "47", "51", "", "75", "82"]),
        (400., ["Closed", "12", "24", "", "B7", "54", "62", "", "81"]),
        (495., ["Sent", "14", "25", "32", "", "53", "69", "79", ""]),
    ] {
        for (i, s) in column.into_iter().enumerate() {
            if !s.is_empty() {
                let y = 68. + 32. * i as f32;
                input
                    .words
                    .push(ocr(s, x, if s == "38" { y - 9. } else { y }));
            }
        }
    }
    input.words.reverse();
    let doc = document(vec![input.clone()]);
    assert!(doc.stats.accounted());
    let table = doc.elements.iter().find(|e| e.role == Role::Table).unwrap();
    assert_eq!((table.rows, table.cols), (9, 5));
    let cell = |r, c| {
        table
            .cells
            .iter()
            .find(|e| e.row == r && e.col == c)
            .unwrap()
    };
    for i in 0..8 {
        assert!(cell(i + 1, 1 + i % 4).words.is_empty());
    }
    assert_eq!(cell(3, 2).text, "38");
    assert_eq!(cell(4, 3).text, "B7");
    assert_eq!(cell(5, 3).text, "54");
    assert_eq!(table.words.len(), input.words.len());

    let accepts = |page: &PageInput| {
        layout_context(page, |ctx, free| tables::scan::records(ctx, free).is_some())
    };
    assert!(accepts(&input));
    let mut sparse = input.clone();
    sparse
        .words
        .extend([ocr("Cape", 45., 356.), ocr(".75", 310., 356.)]);
    assert!(!accepts(&sparse));
    let mut divided = input.clone();
    divided.words.push(ocr("Ridge", 45., 112.));
    divided.rules.push(Rect::new(30., 104., 100., 1.));
    assert!(!accepts(&divided));
    // Move the first figure of column two to the midpoint between
    // two closer rows. Both partitions would have enough support.
    for w in &mut input.words {
        let dy = if w.text == "16" {
            12.
        } else if w.baseline >= 132. {
            -8.
        } else {
            0.
        };
        w.baseline += dy;
        w.bbox.y += dy;
    }
    assert!(!accepts(&input));
}

#[test]
fn scan_requires_one_owner_for_each_amount_fragment() {
    let ocr = |s: &str, x, y| Word {
        origin: Origin::Ocr,
        ..word(s, x, y, 10.)
    };
    let mut input = page(1, vec![]);
    for (x, column) in [
        (40., ["Line", "New", "Old", "Other", "Later", "Last"]),
        (200., ["Price", "140", "182", "190", "265", "312"]),
        (300., ["Refund", "170", "153", "80", "81", ""]),
        (410., ["Rate", "21", "22", "23", "24", "26"]),
    ] {
        for (i, s) in column.into_iter().enumerate() {
            if !s.is_empty() {
                input.words.push(ocr(s, x, 60. + 24. * i as f32));
            }
        }
    }
    input.words.extend([
        ocr("-", 182., 84.),
        ocr("$", 191., 84.),
        ocr("(", 291., 108.),
        ocr(")", 318., 108.),
        ocr("%", 423., 132.),
        ocr("1,", 187., 156.),
        ocr("-", 305., 180.),
    ]);
    input.words.reverse();
    let accepts =
        |p: &PageInput| layout_context(p, |ctx, free| tables::scan::records(ctx, free).is_some());
    assert!(accepts(&input));
    let doc = document(vec![input.clone()]);
    assert!(doc.stats.accounted());
    let table = doc.elements.iter().find(|e| e.role == Role::Table).unwrap();
    assert_eq!((table.rows, table.cols), (6, 4));
    for (r, c, text) in [
        (1, 1, "-$140"),
        (2, 2, "(153)"),
        (3, 3, "23%"),
        (4, 1, "1,265"),
        (5, 2, "-"),
    ] {
        let cell = table
            .cells
            .iter()
            .find(|v| v.row == r && v.col == c)
            .unwrap();
        assert_eq!(cell.text.replace(' ', ""), text);
        assert_eq!(
            cell.words
                .iter()
                .map(|&i| input.words[i as usize].text.as_str())
                .collect::<String>(),
            text
        );
    }
    let mut divided = input.clone();
    divided.rules.push(Rect::new(190., 67., 0.5, 30.));
    assert!(!accepts(&divided));
    let mut across = input.clone();
    let minus = across
        .words
        .iter_mut()
        .find(|w| w.text == "-" && w.bbox.x == 182.)
        .unwrap();
    minus.bbox.y -= 2.;
    minus.baseline -= 2.;
    across.rules.push(Rect::new(175., 79.5, 40., 0.25));
    assert!(!accepts(&across));
    let mut isolated = input.clone();
    let dash = isolated
        .words
        .iter_mut()
        .find(|w| w.text == "-" && w.bbox.x == 305.)
        .unwrap();
    dash.bbox.y -= 5.;
    dash.baseline -= 5.;
    assert!(accepts(&isolated));
    isolated.rules.push(Rect::new(30., 174., 440., 0.25));
    assert!(!accepts(&isolated));
    isolated.rules[0] = Rect::new(300., 174., 20., 0.25);
    assert!(!accepts(&isolated));
    isolated.rules[0] = Rect::new(200., 174., 20., 0.25);
    assert!(accepts(&isolated));
    let mut unmatched = input.clone();
    unmatched.words.retain(|w| w.text != ")");
    assert!(!accepts(&unmatched));
    let mut stray = input.clone();
    stray.words.push(ocr("-", 250., 108.));
    assert!(!accepts(&stray));
    input.words.push(ocr("-", 200., 204.));
    assert!(!accepts(&input));
}

#[test]
fn full_text_matrix_retains_its_drawn_boundaries() {
    let mut input = page(1, vec![]);
    for y in [60., 110., 160., 210., 260.] {
        input.rules.push(Rect::new(40., y, 450., 0.));
    }
    for x in [40., 190., 340., 490.] {
        input.rules.push(Rect::new(x, 60., 0., 200.));
    }
    for row in 0..4 {
        for col in 0..3 {
            let x = 48. + 150. * col as f32;
            let y = 80. + 50. * row as f32;
            line(&mut input.words, &["Check", "the", "manual"], x, y, 10.);
            line(
                &mut input.words,
                &["before", "proceeding."],
                x,
                y + 13.,
                10.,
            );
        }
    }
    let doc = document(vec![input]);
    assert!(doc.stats.accounted());
    assert!(
        doc.elements
            .iter()
            .any(|e| e.role == Role::Table && e.rows == 4 && e.cols == 3)
    );
}

#[test]
fn an_underlined_amount_heading_anchors_a_small_schedule() {
    let mut input = page(
        1,
        vec![
            word("Charge", 202., 60., 10.),
            word("Local", 40., 80., 10.),
            word("$3.00", 210., 80., 10.),
            word("Regional", 40., 100., 10.),
            word("$5.00", 210., 100., 10.),
        ],
    );
    input.rules.push(Rect::new(200., 62., 38., 0.));
    let read = |p: &PageInput| layout_context(p, tables::framed::schedule);
    let t = read(&input).unwrap();
    assert_eq!((t.rows, t.cols, t.words().count()), (3, 2, 5));
    assert!(t.cells[0].words.is_empty());
    assert_eq!(t.cells[1].words, [0]);
    input.words[4].bbox.x += 40.;
    assert!(read(&input).is_none());
}

#[test]
fn paint_preserves_wrapped_text_and_refuses_a_missing_cell() {
    let mut input = page(1, vec![]);
    for (i, name) in ["Site", "Town", "Team"].iter().enumerate() {
        let x = 60. + 100. * i as f32;
        input.words.push(word(name, x, 58., 10.));
        input.rules.push(Rect::new(x, 60., 94., 0.));
        for row in 0..3 {
            let top = 60. + row as f32 * 24.;
            input.fills.push(Rect::new(x, top, 94., 24.));
            input.words.push(word("West", x + 2., top + 10., 10.));
            if row == 0 && i == 2 {
                input.words.push(word("Unit", x + 2., top + 21., 10.));
            }
        }
    }
    let read = |p: &PageInput| layout_context(p, tables::paint::standalone);
    let t = read(&input).unwrap();
    assert_eq!((t.rows, t.cols), (4, 3));
    assert_eq!(t.words().count(), input.words.len());
    assert_eq!(t.cells[5].words.len(), 2);
    input.fills.pop();
    assert!(read(&input).is_none());
}

#[test]
fn parallel_ruled_panels_have_separate_headers_and_records() {
    let mut input = page(1, vec![]);
    for left in [40., 310.] {
        for y in [60., 80., 100., 120., 140.] {
            input.rules.push(Rect::new(left, y, 200., 0.));
        }
        for x in [0., 50., 100., 150., 200.] {
            input.rules.push(Rect::new(left + x, 60., 0., 80.));
        }
        for (col, month) in ["Jan", "Feb", "Mar"].iter().enumerate() {
            input
                .words
                .push(word(month, left + 55. + 50. * col as f32, 73., 10.));
        }
        for (row, name) in ["Lake", "Park", "East"].iter().enumerate() {
            let y = 93. + 20. * row as f32;
            input.words.push(word(name, left + 5., y, 10.));
            for col in 0..3 {
                input
                    .words
                    .push(word("12", left + 55. + 50. * col as f32, y, 10.));
            }
        }
    }
    layout_context(&input, |ctx, usable| {
        let sheet = finder::Sheet::cut(ctx, usable);
        let field = finder::Field {
            bbox: Rect::new(40., 60., 470., 80.),
            pieces: (0..sheet.pieces.len()).collect(),
            words: input.words.len(),
            likely: 0.95,
        };
        let mut grids = lattice::grids(&input, &[]);
        let tables = tables::open::parallel(ctx, &sheet, &field, &grids, usable).unwrap();
        assert_eq!(tables.len(), 2);
        for t in &tables {
            assert_eq!((t.rows, t.cols, t.words().count()), (4, 4, 15));
            assert!(!t.cells[4].header);
        }
        grids[1].row_edges[1] += 5.;
        assert!(tables::open::parallel(ctx, &sheet, &field, &grids, usable).is_none());
    });
}

#[test]
fn short_panels_keep_their_own_descriptions_in_reading_order() {
    let mut words = vec![];
    line(&mut words, &["Client", "status"], 45., 100., 13.);
    line(&mut words, &["Payment", "status"], 330., 100., 13.);
    line(&mut words, &["Current", "account"], 45., 130., 17.);
    line(&mut words, &["Awaiting", "receipt"], 330., 130., 17.);
    let doc = document(vec![page(1, words)]);
    assert!(doc.stats.accounted());
    assert_eq!(
        body_text(&doc, 1),
        "Client status Current account Payment status Awaiting receipt"
    );
}

#[test]
fn narrow_word_spaces_keep_short_lines_in_row_order() {
    let mut words = vec![];
    for (name, text, x) in [("Other", "Current", 125.), ("Rapid", "Pending", 45.)] {
        line(&mut words, &[name, "status"], x, 100., 12.);
        line(&mut words, &[text], x, 130., 17.);
    }
    let doc = document(vec![page(1, words)]);
    assert!(doc.stats.accounted());
    assert_eq!(
        body_text(&doc, 1),
        "Rapid status Other status Pending Current"
    );
}

#[test]
fn display_emphasis_preserves_source_weight_and_plain_output() {
    let mut doc = document(vec![page(1, vec![word("Summary", 40., 100., 12.)])]);
    let e = &mut doc.elements[0];
    e.role = Role::Paragraph;
    e.origin = Origin::Ocr;
    e.bold = false;
    e.display = true;
    assert_eq!(
        markdown(&doc, RenderOptions::default()).trim(),
        "**Summary**"
    );
    assert_eq!(markdown(&doc, RenderOptions::plain()).trim(), "Summary");
    assert!(!doc.elements[0].bold);
    doc.elements[0].origin = Origin::Native;
    assert_eq!(markdown(&doc, RenderOptions::default()).trim(), "Summary");
}
