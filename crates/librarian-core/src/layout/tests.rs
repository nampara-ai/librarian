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
        observed: None,
        whole: &[],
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
fn a_sentence_that_runs_on_keeps_its_paragraph() {
    let blocks = |upper: &[&str], lower: &[&str], x: f32, baseline: f32| {
        let mut words = vec![];
        for above in [60., 72., 84.] {
            let row = ["The", "committee", "of", "the", "county", "met"];
            line(&mut words, &row, 72., above, 10.);
        }
        line(&mut words, upper, 72., 120., 10.);
        line(&mut words, lower, x, baseline, 10.);
        let input = page(1, words);
        let fonts = [Font::default()];
        let stats = text::DocStats::measure(std::iter::once(&input));
        let ctx = text::Ctx {
            observed: None,
            whole: &[],
            page: &input,
            fonts: &fonts,
            stats: &stats,
        };
        let ids = (0..input.words.len() as u32).collect::<Vec<_>>();
        blocks::flow_blocks(&ctx, &ids).len()
    };
    let full = ["It", "decided", "to", "leave", "the", "whole"];
    assert_eq!(blocks(&full, &["question", "open."], 72., 137.), 2);
    assert_eq!(blocks(&full, &["Question", "open."], 72., 137.), 3);
    assert_eq!(
        blocks(&["It", "decided"], &["question", "open."], 72., 137.),
        3
    );
    let short = ["It", "decided", "to", "leave"];
    assert_eq!(blocks(&short, &["unquestionably."], 100., 132.), 2);
    assert_eq!(blocks(&short, &["open."], 100., 132.), 3);
}

#[test]
fn a_paragraph_parted_between_its_lines_is_joined() {
    let paragraphs = |next: &str, gap: f32| {
        let mut words = vec![];
        let above = ["The", "committee", "of", "the", "county", "met"];
        line(&mut words, &above, 72., 100., 10.);
        line(&mut words, &above, 72., 112., 10.);
        // A row of dots looks like an entry of a table of contents.
        let dots = ["It", "decided", "....", "to", "leave", "the"];
        line(&mut words, &dots, 72., 124., 10.);
        line(&mut words, &[next, "open", "until"], 72., 124. + gap, 10.);
        line(&mut words, &["the", "next", "day."], 72., 136. + gap, 10.);
        let document = document(vec![page(1, words)]);
        assert!(document.stats.accounted());
        let texts = document.elements.iter().map(|e| e.text.clone());
        texts.collect::<Vec<_>>()
    };
    let whole = paragraphs("question", 12.);
    assert_eq!(whole.len(), 1, "{whole:?}");
    assert!(whole[0].ends_with("to leave the question open until the next day."));
    assert_eq!(paragraphs("Question", 12.).len(), 2);
    assert_eq!(paragraphs("question", 24.).len(), 2);
}

#[test]
fn a_change_of_weight_does_not_part_a_sentence() {
    let blocks = |next: &str| {
        let mut words = vec![];
        for (at, row) in [
            ["The", "committee", "of", "the", "county", "met"],
            ["It", "decided", "to", "leave", "the", "whole"],
            [next, "open", "until", "the", "next", "day."],
        ]
        .iter()
        .enumerate()
        {
            line(&mut words, row, 72., 60. + 12. * at as f32, 10.);
        }
        words[12..].iter_mut().for_each(|word| word.font = 1);
        let input = page(1, words);
        let bold = Font {
            bold: true,
            ..Default::default()
        };
        let fonts = [Font::default(), bold];
        let stats = text::DocStats::measure(std::iter::once(&input));
        let ctx = text::Ctx {
            observed: None,
            whole: &[],
            page: &input,
            fonts: &fonts,
            stats: &stats,
        };
        let ids = (0..input.words.len() as u32).collect::<Vec<_>>();
        blocks::flow_blocks(&ctx, &ids).len()
    };
    assert_eq!(blocks("question"), 1);
    assert_eq!(blocks("Question"), 2);
    assert_eq!(blocks("www.county.org"), 2);
}

#[test]
fn a_line_with_room_for_the_next_word_ends_its_paragraph() {
    let blocks = |rows: &[&[&str]]| {
        let mut words = vec![];
        for (at, row) in rows.iter().enumerate() {
            line(&mut words, row, 72., 60. + 12. * at as f32, 10.);
        }
        let input = page(1, words);
        let fonts = [Font::default()];
        let stats = text::DocStats::measure(std::iter::once(&input));
        let ctx = text::Ctx {
            observed: None,
            whole: &[],
            page: &input,
            fonts: &fonts,
            stats: &stats,
        };
        let ids = (0..input.words.len() as u32).collect::<Vec<_>>();
        let found = blocks::flow_blocks(&ctx, &ids);
        found.iter().map(|b| b.stacked).collect::<Vec<_>>()
    };
    let full: &[&str] = &["The", "committee", "of", "the", "county", "met", "on"];
    let next: &[&str] = &["Nobody", "knew", "whether", "the", "road", "was", "open"];
    assert_eq!(
        blocks(&[full, &["the", "third", "day."], next]),
        [false, false]
    );
    assert_eq!(blocks(&[&["Third", "day"], next, full]), [false, true]);
    // Without room, or with a small letter, the line is a wrapped one.
    assert_eq!(blocks(&[full, next, full]), [false]);
    assert_eq!(
        blocks(&[full, &["the", "third", "day"], &["of", "the", "month"]]),
        [false]
    );
}

#[test]
fn a_number_inside_a_sentence_opens_no_list_item() {
    let blocks = |rows: &[&[&str]]| {
        let mut words = vec![];
        for (at, row) in rows.iter().enumerate() {
            line(&mut words, row, 72., 60. + 12. * at as f32, 10.);
        }
        let input = page(1, words);
        let fonts = [Font::default()];
        let stats = text::DocStats::measure(std::iter::once(&input));
        let ctx = text::Ctx {
            observed: None,
            whole: &[],
            page: &input,
            fonts: &fonts,
            stats: &stats,
        };
        let ids = (0..input.words.len() as u32).collect::<Vec<_>>();
        blocks::flow_blocks(&ctx, &ids).len()
    };
    let open: &[&str] = &["Nende", "isikute", "karantiin", "kehtib", "taas", "alates"];
    let full: &[&str] = &["Nende", "isikute", "karantiin", "kehtib", "taas", "alates,"];
    let first: &[&str] = &["1.", "isikute", "karantiin", "kehtib", "taas", "seal"];
    let date: &[&str] = &["1.", "oktoobrist", "kuni", "aasta", "lõpuni."];
    let second: &[&str] = &["2.", "oktoobrist", "kuni", "aasta", "lõpuni."];
    let case: &[&str] = &["v.", "Ciantar", "ja", "teised."];
    assert_eq!(blocks(&[open, date]), 1);
    assert_eq!(blocks(&[open, case]), 1);
    assert_eq!(blocks(&[full, date]), 2);
    assert_eq!(blocks(&[first, second]), 2);
    assert_eq!(blocks(&[full, &["p.", "431-440."]]), 1);
    let cited: &[&str] = &["Nende", "isikute", "karantiin", "kehtib", "(2012,"];
    assert_eq!(blocks(&[cited, &["6)", "ja", "teised", "lõpuni."]]), 1);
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
            restored: None,
        },
    ];
    let stats = text::DocStats::measure(std::iter::once(&input));
    let ctx = text::Ctx {
        observed: None,
        whole: &[],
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
        observed: None,
        whole: &[],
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
fn headings_get_levels_from_their_type_or_from_the_bookmarks() {
    let mut pages = Vec::new();
    // Three names in the largest type. One or two could be the title.
    let parts = [
        ("Methods", 18.),
        ("Samples", 14.),
        ("Results", 18.),
        ("Limits", 14.),
        ("Outlook", 18.),
        ("Sources", 14.),
    ];
    for (n, pair) in parts.chunks(2).enumerate() {
        let mut words = Vec::new();
        for (i, &(name, size)) in pair.iter().enumerate() {
            let top = 90. + 200. * i as f32;
            words.push(word(name, 60., top, size));
            for k in 0..5 {
                let texts: Vec<&str> =
                    "the samples were kept cold until the end of the day and then read"
                        .split(' ')
                        .collect();
                line(&mut words, &texts, 60., top + 40. + 13. * k as f32, 10.);
            }
        }
        pages.push(page(n as u32 + 1, words));
    }
    let mut input = DocumentInput {
        format: "test".into(),
        fonts: vec![Font::default()],
        pages,
        outline: Vec::new(),
    };
    let levels = |document: &Document| -> Vec<(String, Option<u8>)> {
        let heads = document.elements.iter().filter(|e| e.role == Role::Heading);
        heads.map(|e| (e.text.clone(), e.level)).collect()
    };
    let names = |levels: [u8; 6]| -> Vec<(String, Option<u8>)> {
        let named = parts.iter().zip(levels);
        named
            .map(|((name, _), level)| ((*name).to_owned(), Some(level)))
            .collect()
    };
    assert_eq!(levels(&reconstruct(&input)), names([1, 2, 1, 2, 1, 2]));

    for (i, level) in [1, 2, 3, 1, 1, 2].into_iter().enumerate() {
        input.outline.push(OutlineItem {
            title: parts[i].0.into(),
            page: 1 + i as u32 / 2,
            level,
            ..Default::default()
        });
    }
    let document = reconstruct(&input);
    assert_eq!(levels(&document), names([1, 2, 3, 1, 1, 2]));
    let nodes = document.hierarchy.unwrap().nodes;
    assert_eq!(nodes[2].parent_order, Some(nodes[1].order));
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

/// The regions of the layout model own words, never parts of a line, and set
/// the order. What no region holds is read where it stands.
#[test]
fn ranked_regions_hold_whole_lines_and_lead_the_reading() {
    let mut words = Vec::new();
    line(
        &mut words,
        &["Second", "story", "ends", "here"],
        72.0,
        100.0,
        10.0,
    );
    line(
        &mut words,
        &["First", "story", "comes", "before"],
        330.0,
        100.0,
        10.0,
    );
    line(&mut words, &["Inset", "label"], 350.0, 300.0, 10.0);
    line(
        &mut words,
        &["Unclaimed", "closing", "line"],
        72.0,
        600.0,
        10.0,
    );
    let region = |kind, x: f32, y: f32, w: f32, h: f32, order| ModelRegion {
        kind,
        bbox: Rect::new(x, y, w, h),
        score: 0.9,
        order: Some(order),
        also: Vec::new(),
        table: None,
    };
    let mut sheet = page(1, words);
    sheet.regions = Some(vec![
        region(RegionKind::Text, 330.0, 88.0, 120.0, 16.0, 0),
        // The box ends before the last word of its line.
        region(RegionKind::Text, 72.0, 88.0, 75.0, 16.0, 1),
        region(RegionKind::Picture, 330.0, 200.0, 200.0, 200.0, 2),
        region(RegionKind::Caption, 345.0, 290.0, 80.0, 16.0, 3),
    ]);
    let document = document(vec![sheet]);
    assert!(document.stats.accounted(), "{:?}", document.stats);
    let read: Vec<(Role, &str)> = document
        .elements
        .iter()
        .map(|e| (e.role, e.text.as_str()))
        .collect();
    assert_eq!(
        read,
        [
            (Role::Paragraph, "First story comes before"),
            (Role::Paragraph, "Second story ends here"),
            (Role::Paragraph, "Unclaimed closing line"),
            (Role::Picture, ""),
            (Role::Caption, "Inset label"),
        ]
    );
}

/// The model may rank the regions of a column out of place. A column is read
/// downwards all the same, and a numbered line in the margin is the heading of
/// the clause beside it.
#[test]
fn a_column_is_read_downwards_with_the_side_headings_before_their_clauses() {
    let mut words = Vec::new();
    let mut regions = Vec::new();
    let mut region = |kind, x: f32, y: f32, w: f32, order| {
        regions.push(ModelRegion {
            kind,
            bbox: Rect::new(x, y - 12.0, w, 16.0),
            score: 0.9,
            order: Some(order),
            also: vec![Rival {
                kind: RegionKind::SectionHeader,
                score: 0.2,
            }],
            table: None,
        });
    };
    for (at, (clause, order)) in [("16.", 5), ("17.", 3), ("18.", 4)].into_iter().enumerate() {
        let y = 100.0 + 60.0 * at as f32;
        line(&mut words, &[clause, "Payment"], 80.0, y, 10.0);
        region(RegionKind::Aside, 78.0, y, 80.0, at as u32);
        let text = ["In", clause, "the", "buyer", "shall", "pay", "in", "full"];
        line(&mut words, &text, 200.0, y, 10.0);
        region(RegionKind::Text, 198.0, y, 320.0, order);
    }
    let mut sheet = page(1, words);
    sheet.regions = Some(regions);
    let document = document(vec![sheet]);
    assert!(document.stats.accounted(), "{:?}", document.stats);
    let read: Vec<(Role, &str)> = document
        .elements
        .iter()
        .map(|e| (e.role, &e.text[..6]))
        .collect();
    assert_eq!(
        read,
        [
            (Role::Heading, "16. Pa"),
            (Role::Paragraph, "In 16."),
            (Role::Heading, "17. Pa"),
            (Role::Paragraph, "In 17."),
            (Role::Heading, "18. Pa"),
            (Role::Paragraph, "In 18."),
        ]
    );
}

/// Two columns whose lines share their baselines, with a picture between them
/// that leaves too little white for a gutter.
#[test]
fn a_picture_between_two_columns_parts_their_lines() {
    let mut words = Vec::new();
    for row in 0..14 {
        let y = 100.0 + 12.0 * row as f32;
        let left = ["left", "column", "of", "the", "sheet"];
        line(&mut words, &left, 100.0, y, 10.0);
        let right = ["right", "column", "of", "the", "sheet"];
        line(&mut words, &right, 280.0, y, 10.0);
    }
    let mut sheet = page(1, words);
    sheet.images = vec![Rect::new(215.0, 110.0, 63.0, 60.0)];
    let document = document(vec![sheet]);
    assert!(document.stats.accounted(), "{:?}", document.stats);
    let mixed = |e: &&Element| e.text.contains("left") && e.text.contains("right");
    assert_eq!(document.elements.iter().filter(mixed).count(), 0);
}

/// A page header in large type that the model half takes for a title is one,
/// but not a line that runs on over the pages.
#[test]
fn a_page_header_becomes_a_heading_unless_it_runs_over_the_pages() {
    let sheet = |number: u32, title: &str| {
        let mut words = Vec::new();
        line(&mut words, &[title, "of", "Choosing"], 72.0, 60.0, 24.0);
        for row in 0..12 {
            let y = 120.0 + 14.0 * row as f32;
            let text = ["The", "body", "of", "the", "page", "runs", "on", "here"];
            line(&mut words, &text, 72.0, y, 10.0);
        }
        let region = |kind, y: f32, h: f32, order, also| ModelRegion {
            kind,
            bbox: Rect::new(70.0, y, 400.0, h),
            score: 0.8,
            order: Some(order),
            also,
            table: None,
        };
        let title = Rival {
            kind: RegionKind::Title,
            score: 0.4,
        };
        let mut sheet = page(number, words);
        sheet.regions = Some(vec![
            region(RegionKind::PageHeader, 36.0, 32.0, 0, vec![title]),
            region(RegionKind::Text, 108.0, 180.0, 1, Vec::new()),
        ]);
        sheet
    };
    let headers = |second: &str| {
        let document = document(vec![sheet(1, "Art"), sheet(2, second)]);
        let tops = document.elements.iter().filter(|e| e.bbox.y < 80.0);
        tops.filter(|e| e.role == Role::Header).count()
    };
    assert_eq!(headers("Craft"), 0);
    assert_eq!(headers("Art"), 2);
}

/// On a page set in columns the caption of a photograph is the text that lies
/// across. Beside the picture it is text, inside it belongs to the picture.
#[test]
fn a_caption_across_the_columns_is_no_label_of_the_picture() {
    let caption = |y: f32| {
        let mut words: Vec<Word> = (0..10)
            .map(|k| Word {
                text: "東京の空は青く晴れて人が多い".repeat(4),
                bbox: Rect::new(500.0 - 20.0 * k as f32, 60.0, 10.0, 560.0),
                size: 10.0,
                quarter_turns: 1,
                rotated: true,
                ..Default::default()
            })
            .collect();
        words.push(word("駅前に集まる人々", 120.0, y, 10.0));
        let mut sheet = page(1, words);
        sheet.images.push(Rect::new(100.0, 300.0, 200.0, 150.0));
        let document = document(vec![sheet]);
        assert!(document.stats.accounted(), "{:?}", document.stats);
        markdown(&document, Default::default()).contains("駅前に集まる人々")
    };
    assert!(caption(455.0));
    assert!(!caption(380.0));
}

/// The grid of a chart is no table. Its words, turned ones included, return to
/// the page and are placed once.
#[test]
fn a_grid_that_the_model_sees_as_a_chart_gives_back_each_word_once() {
    let mut words = Vec::new();
    for (row, y) in [115.0, 145.0, 175.0, 205.0].into_iter().enumerate() {
        for (column, x) in [110.0, 210.0, 310.0].into_iter().enumerate() {
            words.push(word(&format!("r{row}c{column}"), x, y, 10.0));
        }
    }
    words[0].rotated = true;
    words[0].quarter_turns = 3;
    let mut sheet = page(1, words);
    for y in [100.0, 130.0, 160.0, 190.0, 220.0] {
        sheet.rules.push(Rect::new(100.0, y, 300.0, 0.0));
    }
    for x in [100.0, 200.0, 300.0, 400.0] {
        sheet.rules.push(Rect::new(x, 100.0, 0.0, 120.0));
    }
    let tables = |sheet: PageInput| {
        let document = document(vec![sheet]);
        assert!(document.stats.accounted(), "{:?}", document.stats);
        let tables = document.elements.iter().filter(|e| e.role == Role::Table);
        tables.count()
    };
    assert_eq!(tables(sheet.clone()), 1);
    sheet.regions = Some(vec![ModelRegion {
        kind: RegionKind::Chart,
        bbox: Rect::new(95.0, 95.0, 310.0, 130.0),
        score: 0.9,
        order: Some(0),
        also: Vec::new(),
        table: None,
    }]);
    assert_eq!(tables(sheet), 0);
}

/// The model calls a chart a picture. One that was read stands once, with its
/// data and in the place of the picture, and gives back no word.
#[test]
fn a_chart_that_was_read_takes_the_place_of_the_picture() {
    let mut words = Vec::new();
    line(
        &mut words,
        &["text", "above", "the", "chart"],
        72.0,
        100.0,
        10.0,
    );
    line(&mut words, &["10", "20", "30"], 100.0, 250.0, 8.0);
    line(
        &mut words,
        &["text", "below", "the", "chart"],
        72.0,
        400.0,
        10.0,
    );
    let mut sheet = page(1, words);
    sheet.charts = vec![librarian_charts::Chart {
        frame: librarian_charts::Frame::new(90.0, 150.0, 400.0, 300.0),
        title: None,
        axes: Vec::new(),
        corner: None,
        categories: Vec::new(),
        series: Vec::new(),
        confidence: 0.9,
        proven: true,
        words: vec![4, 5, 6],
        notes: Vec::new(),
    }];
    let region = |kind, y: f32, h: f32, order| ModelRegion {
        kind,
        bbox: Rect::new(70.0, y, 350.0, h),
        score: 0.9,
        order: Some(order),
        also: Vec::new(),
        table: None,
    };
    sheet.regions = Some(vec![
        region(RegionKind::Text, 90.0, 14.0, 0),
        region(RegionKind::Chart, 145.0, 160.0, 1),
        region(RegionKind::Text, 390.0, 14.0, 2),
    ]);
    let document = document(vec![sheet]);
    assert!(document.stats.accounted(), "{:?}", document.stats);
    let parts = document.elements.iter();
    let parts: Vec<_> = parts.map(|e| (e.role, e.chart.is_some())).collect();
    assert_eq!(
        parts,
        [
            (Role::Paragraph, false),
            (Role::Picture, true),
            (Role::Paragraph, false)
        ]
    );
}

/// The model often sees a label and its text as one region. Where the file states
/// the type, a bold line keeps its own line. The type of a scan states nothing.
#[test]
fn type_that_the_file_states_parts_a_region() {
    let read = |origin| {
        let mut words = Vec::new();
        line(&mut words, &["Opening", "hours"], 72.0, 200.0, 10.0);
        let bold = words.len() - 2;
        for (row, texts) in [
            [
                "the", "gates", "open", "at", "eight", "in", "the", "morning",
            ],
            [
                "and", "close", "again", "when", "it", "is", "getting", "dark",
            ],
        ]
        .iter()
        .enumerate()
        {
            line(&mut words, texts, 72.0, 212.0 + 12.0 * row as f32, 10.0);
        }
        words[bold..bold + 2].iter_mut().for_each(|w| w.font = 1);
        words.iter_mut().for_each(|w| w.origin = origin);
        let mut sheet = page(1, words);
        sheet.regions = Some(vec![ModelRegion {
            kind: RegionKind::Text,
            bbox: Rect::new(70.0, 190.0, 400.0, 40.0),
            score: 0.9,
            order: Some(0),
            also: Vec::new(),
            table: None,
        }]);
        let document = reconstruct(&DocumentInput {
            format: "test".into(),
            fonts: vec![
                Font::default(),
                Font {
                    bold: true,
                    ..Font::default()
                },
            ],
            pages: vec![sheet],
            outline: Vec::new(),
        });
        assert!(document.stats.accounted(), "{:?}", document.stats);
        let parts = document.elements.iter();
        parts.map(|e| e.text.clone()).collect::<Vec<_>>()
    };
    let text = "the gates open at eight in the morning and close again when it is getting dark";
    assert_eq!(read(Origin::Native), [format!("Opening hours\n{text}")]);
    assert_eq!(read(Origin::Ocr), [format!("Opening hours {text}")]);
}

/// The words read inside a diagram stay with it, at its place on the page. A
/// passage that was pasted as an image is read as text, and type that the file
/// prints over an image is text of the page.
#[test]
fn lettering_stays_with_its_picture_and_a_pasted_passage_does_not() {
    let read = |pasted: bool, origin: Origin| {
        let image = if pasted {
            Rect::new(100.0, 185.0, 260.0, 80.0)
        } else {
            Rect::new(100.0, 150.0, 400.0, 200.0)
        };
        let mut words = Vec::new();
        let above = ["the", "cycle", "can", "be", "drawn", "as", "follows"];
        let below = ["our", "project", "set", "out", "to", "explore", "it"];
        line(&mut words, &above, 72.0, 120.0, 10.0);
        line(&mut words, &below, 72.0, 400.0, 10.0);
        let native = words.len();
        if pasted {
            for row in 0..5 {
                let texts = [
                    "these", "lines", "were", "pasted", "from", "another", "sheet",
                ];
                line(&mut words, &texts, 110.0, 200.0 + 13.0 * row as f32, 10.0);
            }
        } else {
            for (text, x, y) in [("READERS", 400.0, 180.0), ("PUBLISHERS", 120.0, 182.0)] {
                line(&mut words, &[text], x, y, 10.0);
            }
            line(&mut words, &["LIBRARIES"], 260.0, 320.0, 10.0);
        }
        words[native..].iter_mut().for_each(|w| w.origin = origin);
        let mut sheet = page(1, words);
        sheet.images = vec![image];
        sheet.raster_regions = vec![RasterRegion {
            bbox: image,
            rejected_strips: None,
            status: RasterStatus::Recognized,
            ruled: false,
            asset: None,
        }];
        let document = document(vec![sheet]);
        assert!(document.stats.accounted(), "{:?}", document.stats);
        document
    };
    let roles = |document: &Document| {
        let elements = document.elements.iter();
        elements.map(|e| e.role).collect::<Vec<_>>()
    };
    let diagram = read(false, Origin::Ocr);
    let (text, picture) = (Role::Paragraph, Role::Picture);
    assert_eq!(roles(&diagram), [text, picture, text]);
    assert_eq!(diagram.elements[1].words.len(), 3);
    let passage = read(true, Origin::Ocr);
    let texts = passage.elements.iter().filter(|e| e.role == text);
    let texts: Vec<_> = texts.map(|e| e.words.len()).collect();
    assert_eq!(texts, [7, 35, 7]);
    let background = &passage.elements[0];
    assert!(background.role == picture && background.words.is_empty());
    let printed = read(false, Origin::Native);
    let mut pictures = printed.elements.iter().filter(|e| e.role == picture);
    assert!(pictures.all(|e| e.words.is_empty()));
}

/// Names printed left of a grid are its first column. The ends of the lines of
/// a text column that stands there are not. The page model has read the page,
/// so the drawn grid is asked before the finder of open tables.
#[test]
fn a_grid_takes_labels_beside_it_but_not_the_ends_of_running_lines() {
    let columns = |running: bool| {
        let mut words = Vec::new();
        for (row, y) in [115.0, 145.0, 175.0, 205.0].into_iter().enumerate() {
            words.push(word("label", 270.0, y, 10.0));
            if running {
                line(
                    &mut words,
                    &["these", "words", "run", "into", "the"],
                    157.5,
                    y,
                    10.0,
                );
            }
            for x in [310.0, 410.0, 510.0] {
                words.push(word(&format!("{row}7"), x, y, 10.0));
            }
        }
        let mut sheet = page(1, words);
        for y in [100.0, 130.0, 160.0, 190.0, 220.0] {
            sheet.rules.push(Rect::new(300.0, y, 300.0, 0.0));
        }
        for x in [300.0, 400.0, 500.0, 600.0] {
            sheet.rules.push(Rect::new(x, 100.0, 0.0, 120.0));
        }
        sheet.regions = Some(Vec::new());
        let document = document(vec![sheet]);
        assert!(document.stats.accounted(), "{:?}", document.stats);
        let table = document.elements.iter().find(|e| e.role == Role::Table);
        table.map(|table| table.cols)
    };
    assert_eq!(columns(false), Some(4));
    assert_eq!(columns(true), Some(3));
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
fn a_group_name_covers_the_columns_that_the_page_shows() {
    // The heading row as it was read: words, columns, and the text of each cell.
    let read = |names: &[&str], held: &[(&str, f32, u32, u32)]| {
        let mut input = page(1, Vec::new());
        let mut cells = Vec::new();
        let mut push = |row, col, colspan, words| {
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
        push(0, 0, 1, Vec::new());
        for &(text, middle, col, colspan) in held {
            let mut ids = Vec::new();
            if !text.is_empty() {
                ids.push(input.words.len() as u32);
                let x = middle - 2.5 * text.len() as f32;
                input.words.push(word(text, x, 70., 10.));
            }
            push(0, col, colspan, ids);
        }
        for (row, fields) in [names, &["41"; 6][..names.len()]].iter().enumerate() {
            for (col, text) in std::iter::once(&"Item").chain(*fields).enumerate() {
                push(
                    1 + row as u32,
                    col as u32,
                    1,
                    vec![input.words.len() as u32],
                );
                let x = 60. + 100. * col as f32 - 2.5 * text.len() as f32;
                let y = 84. + 20. * row as f32;
                input.words.push(word(text, x, y, 10.));
            }
        }
        let mut table = tables::TableNode {
            rows: 3,
            cols: 1 + names.len() as u32,
            cells,
            bbox: Rect::default(),
            ruled: false,
            modelled: false,
            confidence: 0.8,
        };
        let stats = text::DocStats::measure(std::iter::once(&input));
        let ctx = text::Ctx {
            observed: None,
            whole: &[],
            page: &input,
            fonts: &[],
            stats: &stats,
        };
        tables::spans::spread(&ctx, &mut table);
        let named = |c: &&tables::TableCell| c.row == 0 && !c.words.is_empty();
        let named = table.cells.iter().filter(named);
        named.map(|c| (c.col, c.colspan)).collect::<Vec<_>>()
    };
    let quarters = ["First", "Second", "Third", "Fourth"];
    let torn = [("", 0., 1, 1), ("2019", 310., 2, 2), ("", 0., 4, 1)];
    assert_eq!(read(&quarters, &torn), [(1, 4)]);
    // Names at the right end of their own columns.
    let right = [("2023", 260., 1, 2), ("2022", 460., 3, 2)];
    assert_eq!(read(&quarters, &right), [(1, 2), (3, 2)]);
    // The first line of the name of one column.
    let lines = [("Wine", 260., 1, 3)];
    assert_eq!(read(&["Beer", "Spirits", "Consolidated"], &lines), [(2, 1)]);
    // Two names, each over its own column, on a line without a wide gap.
    let two = [
        ("Quarter-one-of-2024", 158.5, 1, 1),
        ("Quarter-one-of-2023", 261.5, 2, 1),
    ];
    assert_eq!(read(&["$", "$"], &two), [(1, 1), (2, 1)]);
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
            observed: None,
            whole: &[],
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
fn shaded_and_framed_cells_form_a_grid() {
    let shape = |input: &PageInput| {
        lattice::grids(input, &[])
            .iter()
            .map(|g| (g.rows, g.cols, g.solid))
            .collect::<Vec<_>>()
    };
    let words: Vec<_> = (0..12)
        .map(|i| {
            word(
                "Entry",
                110. + 100. * (i % 3) as f32,
                104. + 20. * (i / 3) as f32,
                10.,
            )
        })
        .collect();
    let cell = |i: usize, space: f32| {
        Rect::new(
            100. + 100. * (i % 3) as f32,
            100. + 20. * (i / 3) as f32,
            100. - space,
            20. - space,
        )
    };
    // Cells painted in two colours in turn, without any line.
    let mut input = page(1, words.clone());
    for i in 0..12 {
        input.fills.push(cell(i, 0.));
        input.tones.push([0xdddddd, 0xeeeecc][(i % 3 + i / 3) % 2]);
    }
    assert_eq!(shape(&input), [(4, 3, true)]);
    // White boxes cannot be seen on white paper.
    input.tones.fill(0xffffff);
    assert!(shape(&input).iter().all(|grid| !grid.2));
    // A frame around every cell, with a space of three points between them.
    let mut input = page(1, words);
    for i in 0..12 {
        let r = cell(i, 3.);
        input.rules.push(Rect::new(r.x, r.y, r.w, 0.));
        input.rules.push(Rect::new(r.x, r.bottom(), r.w, 0.));
        input.rules.push(Rect::new(r.x, r.y, 0., r.h));
        input.rules.push(Rect::new(r.right(), r.y, 0., r.h));
    }
    assert_eq!(shape(&input), [(4, 3, true)]);
}

#[test]
fn a_doubled_word_costs_one_page_its_lines_and_not_the_file() {
    let pages: Vec<_> = (1..=2)
        .map(|number| {
            let mut input = page(
                number,
                (0..9)
                    .map(|i| {
                        let (x, y) = (110. + 100. * (i % 3) as f32, 113. + 20. * (i / 3) as f32);
                        word("Entry", x, y, 10.)
                    })
                    .collect(),
            );
            for i in 0..4 {
                let step = i as f32;
                input
                    .rules
                    .push(Rect::new(100., 100. + 20. * step, 300., 0.));
                input
                    .rules
                    .push(Rect::new(100. + 100. * step, 100., 0., 60.));
            }
            input
        })
        .collect();
    let input = DocumentInput {
        format: "test".into(),
        fonts: vec![Font::default()],
        pages,
        ..Default::default()
    };
    let mut document = reconstruct(&input);
    assert!(document.stats.accounted() && document.stats.simplified_pages.is_empty());
    let cells = &mut document.elements[0].cells;
    let word = cells[0].words[0];
    cells[1].words.push(word);
    let document = super::reconstruct::simplified(&input, document);
    assert!(document.stats.accounted());
    assert_eq!(document.stats.simplified_pages, [1]);
    assert_eq!(document.routing[0].tier, Tier::Review);
    let second = document.elements.iter().find(|e| e.page == 2).unwrap();
    assert_eq!(second.evidence, Evidence::Ruling);
}

#[test]
fn a_page_without_a_layout_keeps_every_word_line_by_line() {
    let mut words = vec![];
    line(&mut words, &["Rent", "is", "due"], 72., 80., 12.);
    line(&mut words, &["on", "the", "first"], 72., 95., 12.);
    words.push(Word {
        hidden: true,
        ..word("draft", 72., 95., 12.)
    });
    line(&mut words, &["day."], 72., 110., 12.);
    let input = page(1, words);
    let stats = text::DocStats::measure(std::iter::once(&input));
    let ctx = text::Ctx {
        observed: None,
        whole: &[],
        page: &input,
        fonts: &[Font::default()],
        stats: &stats,
    };
    let lines = super::reconstruct::page_lines(&ctx);
    let ids: Vec<u32> = lines.iter().flat_map(|e| e.words.clone()).collect();
    assert_eq!(ids, (0..input.words.len() as u32).collect::<Vec<_>>());
    let texts: Vec<(Role, &str)> = lines.iter().map(|e| (e.role, e.text.as_str())).collect();
    let line = |text| (Role::Paragraph, text);
    let (first, last) = (line("Rent is due"), line("day."));
    assert_eq!(
        texts,
        [first, line("on the first"), (Role::Hidden, "draft"), last]
    );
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
        observed: None,
        whole: &[],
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
            observed: None,
            whole: &[],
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

#[test]
fn the_last_entry_of_a_table_goes_on_below_it() {
    use super::tables::{TableCell, TableNode, tail};
    let read = |last: &str, drawn: bool| {
        let mut input = page(1, vec![]);
        for (text, x, y) in [
            ("Lake", 50., 100.),
            ("Harbour", 150., 100.),
            ("Park", 50., 120.),
            (if last == "12" { "44" } else { "South" }, 150., 120.),
            (last, 150., 132.),
            ("Street", 150., 144.),
            ("Notes", 50., 156.),
        ] {
            input.words.push(word(text, x, y, 10.));
        }
        if drawn {
            input.rules.push(Rect::new(40., 123., 200., 0.));
        }
        layout_context(&input, |ctx, usable| {
            let cells = (0..4u32).map(|id| TableCell {
                row: id / 2,
                col: id % 2,
                rowspan: 1,
                colspan: 1,
                header: false,
                words: vec![id],
                rect: input.words[id as usize].bbox,
            });
            let mut table = TableNode {
                bbox: Rect::new(50., 93., 135., 27.),
                rows: 2,
                cols: 2,
                cells: cells.collect(),
                ruled: false,
                modelled: false,
                confidence: 1.,
            };
            let sheet = finder::Sheet::cut(ctx, usable);
            let added = tail::extend(ctx, &sheet, &mut table, usable);
            assert_eq!(added, table.cells[3].words[1..]);
            table.cells[3].words.clone()
        })
    };
    assert_eq!(read("Gate", false), [3, 4, 5]);
    assert_eq!(read("Gate", true), [3]);
    // Two amounts below each other are two rows.
    assert_eq!(read("12", false), [3]);
}

fn layout_context<R>(input: &PageInput, check: impl FnOnce(&text::Ctx, &[bool]) -> R) -> R {
    let stats = text::DocStats::measure(std::iter::once(input));
    let ctx = text::Ctx {
        observed: None,
        whole: &[],
        page: input,
        fonts: &[],
        stats: &stats,
    };
    check(&ctx, &vec![true; input.words.len()])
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
fn a_sign_at_the_edge_of_a_drawn_cell_stays_with_its_amount() {
    // The accounting format puts the minus 60 points before the number.
    let read = |mark: &str, drawn: bool| {
        let mut words = vec![word("2025", 310., 100., 10.), word("2024", 460., 100., 10.)];
        for (row, (first, second)) in [
            (true, true),
            (false, true),
            (true, false),
            (true, true),
            (false, false),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 116. + 16. * row as f32;
            line(
                &mut words,
                &["Item", ["A", "B", "C", "D", "E"][row]],
                60.,
                y,
                10.,
            );
            for (sign, x) in [(first, 250.), (second, 400.)] {
                if sign {
                    words.push(word(mark, x, y, 10.));
                }
                let close = sign && mark == "(";
                let amount = if close { "1,204)" } else { "1,204" };
                words.push(word(amount, x + 60., y, 10.));
            }
        }
        let mut input = page(1, words);
        if drawn {
            for x in [55., 240., 390., 540.] {
                input.rules.push(Rect::new(x, 88., 0., 96.));
            }
            for row in 0..7 {
                let y = 88. + 16. * row as f32;
                input.rules.push(Rect::new(55., y, 485., 0.));
            }
        }
        let mut elements = document(vec![input]).elements.into_iter();
        let table = elements.find(|e| e.role == Role::Table).expect("a table");
        let cells = table.cells.into_iter();
        let whole = cells.map(|c| c.text.replace(' ', ""));
        whole.filter(|t| t == "-1,204" || t == "(1,204)").count()
    };
    assert_eq!(read("-", true), 6);
    // Without lines the dash may be a nil and stays in a cell of its own.
    assert_eq!(read("-", false), 0);
    // A bracket that closes behind an amount belongs to it in any case.
    assert_eq!(read("(", true), 6);
    assert_eq!(read("(", false), 6);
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
fn boxes_are_read_one_by_one_but_a_tinted_row_stays_in_its_table() {
    let mut words = vec![];
    for (name, x) in [("Alpha", 72.), ("Beta", 232.), ("Gamma", 392.)] {
        line(&mut words, &[name, "team"], x, 100., 10.);
        line(&mut words, &["runs", "the", name, "office"], x, 114., 10.);
    }
    let mut boxed = page(1, words);
    for x in [66., 226., 386.] {
        for y in [86., 122.] {
            boxed.rules.push(Rect::new(x, y, 140., 0.));
        }
        for x in [x, x + 140.] {
            boxed.rules.push(Rect::new(x, 86., 0., 36.));
        }
    }
    let mut words = vec![];
    for row in 0..8 {
        let y = 300. + 14. * row as f32;
        line(&mut words, &["Item", "of", "stock"], 72., y, 10.);
        for (col, x) in [250., 350., 450.].into_iter().enumerate() {
            words.push(word(&format!("{}{col}.50", row + 1), x, y, 10.));
        }
    }
    let mut table = page(2, words);
    table.fills.push(Rect::new(66., 388., 440., 26.));
    let doc = document(vec![boxed, table]);
    assert!(doc.stats.accounted());
    assert_eq!(
        body_text(&doc, 1),
        "Alpha team runs the Alpha office Beta team runs the Beta office \
         Gamma team runs the Gamma office"
    );
    let tables = doc.elements.iter().filter(|e| e.role == Role::Table);
    assert_eq!(tables.map(|t| t.page).collect::<Vec<_>>(), [2]);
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

#[test]
fn a_missing_partial_rule_preserves_values_in_each_record() {
    let mut input = page(1, vec![]);
    for y in [100., 120., 160.] {
        input.rules.push(Rect::new(100., y, 240., 0.));
    }
    input.rules.push(Rect::new(100., 140., 160., 0.));
    for x in [100., 180., 260., 340.] {
        for y in [100., 120., 140.] {
            input.rules.push(Rect::new(x, y, 0., 20.));
        }
    }
    for (texts, y) in [
        (["Item", "Fee", "Total"], 114.),
        (["East", "12.50", "25.00"], 134.),
        (["West", "62.50", "75.00"], 154.),
    ] {
        for (col, text) in texts.iter().enumerate() {
            input
                .words
                .push(word(text, 105. + col as f32 * 80., y, 10.));
        }
    }
    layout_context(&input, |ctx, available| {
        let grids = lattice::grids(&input, &[]);
        let table = tables::from_grid(ctx, &grids[0], available).unwrap();
        let totals: Vec<_> = table
            .cells
            .iter()
            .filter(|c| c.col == 2)
            .map(|c| (c.row, c.rowspan, c.words.as_slice()))
            .collect();
        assert_eq!(
            totals,
            [(0, 1, &[2][..]), (1, 1, &[5][..]), (2, 1, &[8][..])]
        );
    });
}

#[test]
fn the_foot_of_a_page_does_not_stand_between_its_columns() {
    let mut words = Vec::new();
    let prose = [
        "the", "members", "of", "the", "board", "met", "twice", "and",
    ];
    for row in 0..40 {
        let y = 90.0 + row as f32 * 12.0;
        line(&mut words, &prose, 60.0, y, 10.0);
        line(&mut words, &prose, 330.0, y, 10.0);
    }
    line(&mut words, &["2", "Annual", "Report"], 60.0, 750.0, 8.0);
    let page = document(vec![page(1, words)]);
    let last = page.elements.last().expect("the page has text");
    assert_eq!(last.text, "2 Annual Report");
}

#[test]
fn numbers_of_a_list_belong_to_the_column_of_its_text() {
    let mut words = Vec::new();
    let prose = [
        "the", "members", "of", "the", "board", "met", "twice", "and",
    ];
    for row in 0..36 {
        let y = 90.0 + row as f32 * 12.0;
        line(&mut words, &prose, 60.0, y, 10.0);
        if row % 3 == 0 {
            line(&mut words, &[&format!("{}.", row / 3 + 2)], 330.0, y, 10.0);
        }
        line(&mut words, &prose[..6], 350.0, y, 10.0);
    }
    let page = document(vec![page(1, words)]);
    let text: Vec<&str> = page.elements.iter().map(|e| e.text.as_str()).collect();
    let left = text.iter().rposition(|text| text.contains("twice and"));
    let right = text
        .iter()
        .position(|text| text.contains("board met") && !text.contains("twice"));
    assert!(left < right, "{text:?}");
}

#[test]
fn an_area_code_does_not_begin_a_list_item() {
    assert_eq!(text::list_marker("(617) 983-6800 or toll free"), None);
    assert_eq!(text::list_marker("(11) 5555-0199"), None);
    assert_eq!(text::list_marker("(3) 100-200 pieces"), Some(4));
    assert_eq!(text::list_marker("(1) 2018-2019 budget"), Some(4));
    assert_eq!(text::list_marker("(617) The Commission"), Some(6));
    assert_eq!(text::list_marker("⎯ as a system"), Some(4));
    for (item, marker) in [
        ("๑๒. นางอรุณ", "๑๒. "),
        ("（２） 特許", "（２） "),
        ("۳۔ متاثر", "۳۔ "),
        ("β) Το σχέδιο", "β) "),
        ("③ 고등부", "③ "),
    ] {
        assert_eq!(text::list_marker(item), Some(marker.len()), "{item}");
    }
    for prose in ["г. Москва", "（注） 特許", "๒๕๖๔ สถาบัน", "๒.๕ เมตร"]
    {
        assert_eq!(text::list_marker(prose), None, "{prose}");
    }
}

#[test]
fn amounts_with_spaces_in_a_typewriter_face_stay_whole() {
    // One blank is as wide as a letter: 0.6 of the type size, and more between the boxes.
    let typed = |words: &mut Vec<Word>, text: &str, x: f32, baseline: f32| {
        let mut at = x;
        for part in text.split(' ') {
            let mut word = word(part, at, baseline, 10.);
            word.bbox.w = 6. * part.len() as f32 - 1.;
            at += 6. * (part.len() + 1) as f32;
            words.push(word);
        }
    };
    let rows = [
        ["Hex bolts M12 x 50 galvanised", "7", "107.74", "754.18"],
        ["Truck tyre 315/80 R22 drive", "2", "1 586.16", "3 172.32"],
        ["Oil filter for the old pump", "4", "239.01", "956.04"],
        ["Pallet strapping kit of ten", "7", "195.79", "1 370.53"],
    ];
    let mut words = vec![];
    for (row, texts) in rows.iter().enumerate() {
        for (text, right) in texts.iter().zip([234., 300., 390., 480.]) {
            typed(
                &mut words,
                text,
                right - 6. * text.len() as f32,
                100. + 14. * row as f32,
            );
        }
    }
    let totals = [
        ("Subtotal", "NAD 6 253.07"),
        ("VAT 15% on goods", "NAD 937.96"),
        ("TOTAL", "NAD 7 191.03"),
    ];
    for (row, (label, sum)) in totals.iter().enumerate() {
        let baseline = 200. + 14. * row as f32 + if row == 2 { 8. } else { 0. };
        typed(&mut words, label, 260., baseline);
        typed(&mut words, sum, 480. - 6. * sum.len() as f32, baseline);
    }
    let count = words.len() as u32;
    let mut input = page(1, words);
    input.rules = [188., 218., 226.]
        .map(|y| Rect::new(260., y, 220., 0.))
        .into();
    let read = document(vec![input]);
    assert_eq!(read.stats.unassigned_words + read.stats.duplicated_words, 0);
    let cells: Vec<&str> = read
        .elements
        .iter()
        .flat_map(|e| &e.cells)
        .map(|c| c.text.as_str())
        .collect();
    for text in rows
        .iter()
        .flatten()
        .chain(totals.iter().flat_map(|(a, b)| [a, b]))
    {
        assert!(cells.contains(text), "{text} in {cells:?}");
    }
    let mut named: Vec<u32> = read
        .elements
        .iter()
        .flat_map(|e| e.words.iter().copied())
        .collect();
    named.sort_unstable();
    assert_eq!(named, (0..count).collect::<Vec<_>>());
}

/// The lines around the headings and around the whole table, none between records.
#[test]
fn records_in_one_drawn_row_come_apart() {
    let mut words = Vec::new();
    let columns = [74.0, 254.0, 344.0];
    let rows = [
        (112.0, ["Type", "Measured", "Return to"]),
        (130.0, ["Occupancy sensor", "Yes", "Presence"]),
        (144.0, ["Schedule", "No", "Next period"]),
        (158.0, ["Learned preference at", "No", "User input"]),
        (167.0, ["different times", "", ""]),
        (181.0, ["Fixed limit", "Yes", "Presence"]),
    ];
    for (y, texts) in rows {
        for (x, text) in columns.iter().zip(texts) {
            let mut at = *x;
            for part in text.split_whitespace() {
                words.push(word(part, at, y, 8.0));
                at += part.len() as f32 * 4.0 + 2.0;
            }
        }
    }
    let mut page = page(1, words);
    for y in [100.0, 118.0, 190.0] {
        page.rules.push(Rect::new(70.0, y, 360.0, 0.5));
    }
    for x in [70.0, 250.0, 340.0, 430.0] {
        page.rules.push(Rect::new(x, 100.0, 0.5, 90.0));
    }
    let document = document(vec![page]);
    assert!(document.stats.accounted());
    let table = document.elements.iter().find(|e| e.role == Role::Table);
    let cells = &table.expect("a table").cells;
    let row = |text: &str| cells.iter().find(|c| c.text == text).map(|c| c.row);
    assert_eq!(cells.iter().map(|c| c.row).max(), Some(4));
    assert_eq!(row("Learned preference at different times"), Some(3));
    assert_eq!(row("User input"), Some(3));
    assert_eq!(cells.iter().filter(|c| c.header).count(), 3);
}

/// A raised "(1)" leaves less than half a type size to the next column.
#[test]
fn a_reference_mark_does_not_close_the_gap_between_two_columns() {
    let rows = [
        ["Region", "Canada", "Europe", "Asia", "Total"],
        ["Year 2018", "427.3", "526.7", "131.3", "1,085.3"],
        ["Year 2017", "742.8", "485.1", "140.4", "1,368.3"],
        ["Year 2016", "706.5", "537.4", "154.5", "1,398.4"],
        ["Year 2015", "688.1", "512.9", "149.7", "1,350.7"],
    ];
    let columns = [74.0, 214.0, 250.0, 330.0, 400.0];
    let mut words = Vec::new();
    for (index, texts) in rows.iter().enumerate() {
        let y = 100.0 + 14.0 * index as f32;
        for (x, text) in columns.iter().zip(texts) {
            let parts: Vec<&str> = text.split(' ').collect();
            line(&mut words, &parts, *x, y, 9.0);
        }
    }
    let after = words.iter().find(|w| w.text == "427.3").map(|w| w.bbox);
    let after = after.expect("the amount").right();
    line(&mut words, &["(1)"], after + 3.0, 112.0, 5.5);
    let document = document(vec![page(1, words)]);
    assert!(document.stats.accounted());
    let table = document.elements.iter().find(|e| e.role == Role::Table);
    let cells = &table.expect("a table").cells;
    let col = |text: &str| {
        cells
            .iter()
            .find(|c| c.text.starts_with(text))
            .map(|c| c.col)
    };
    assert_eq!((col("427.3"), col("526.7")), (Some(1), Some(2)));
    assert_eq!((col("742.8"), col("485.1")), (Some(1), Some(2)));
}

/// Paragraphs side by side share their baselines, but their lines are full.
#[test]
fn paragraphs_in_one_drawn_row_stay_together() {
    let rows = [
        ["Need", "Rule", "Action"],
        [
            "The practice will",
            "Dentists have to",
            "A copy of the text",
        ],
        [
            "bring its website",
            "speak clearly with",
            "went to the office",
        ],
        [
            "up to date before",
            "patients and staff",
            "and was approved by",
        ],
        [
            "the next meeting",
            "in every surgery",
            "all of the partners",
        ],
    ];
    let columns = [72.0, 152.0, 232.0, 320.0];
    let mut words = Vec::new();
    for (index, texts) in rows.iter().enumerate() {
        let y = 112.0 + 10.0 * index as f32 + if index > 0 { 8.0 } else { 0.0 };
        for (x, text) in columns.iter().zip(texts) {
            let parts: Vec<&str> = text.split(' ').collect();
            line(&mut words, &parts, x + 2.0, y, 8.0);
        }
    }
    let mut page = page(1, words);
    for y in [100.0, 118.0, 164.0] {
        page.rules.push(Rect::new(72.0, y, 248.0, 0.5));
    }
    for x in columns {
        page.rules.push(Rect::new(x, 100.0, 0.5, 64.0));
    }
    let document = document(vec![page]);
    let table = document.elements.iter().find(|e| e.role == Role::Table);
    let cells = &table.expect("a table").cells;
    assert_eq!(cells.iter().map(|c| c.row).max(), Some(1));
}

/// Three cells in every row, but the borders below the headings are elsewhere.
#[test]
fn borders_that_do_not_meet_add_no_column() {
    let mut words = Vec::new();
    let mut rules: Vec<Rect> = [100.0, 116.0, 132.0, 148.0]
        .map(|y| Rect::new(70.0, y, 330.0, 0.5))
        .into();
    for (index, (borders, texts)) in [
        ([110.0, 330.0], ["No", "Criteria", "Score"]),
        ([110.0, 260.0], ["1", "Correct", "4"]),
        ([110.0, 260.0], ["2", "Incorrect", "0"]),
    ]
    .into_iter()
    .enumerate()
    {
        let top = 100.0 + 16.0 * index as f32;
        for x in [70.0, borders[0], borders[1], 400.0] {
            rules.push(Rect::new(x, top, 0.5, 16.0));
        }
        for (x, text) in [70.0, borders[0], borders[1]].into_iter().zip(texts) {
            words.push(word(text, x + 6.0, top + 11.0, 8.0));
        }
    }
    let mut page = page(1, words);
    page.rules = rules;
    let document = document(vec![page]);
    let table = document.elements.iter().find(|e| e.role == Role::Table);
    let cells = &table.expect("a table").cells;
    let place = |text: &str| {
        cells
            .iter()
            .find(|c| c.text == text)
            .map(|c| (c.col, c.colspan))
    };
    assert_eq!(place("Score"), Some((2, 1)));
    assert_eq!(place("4"), Some((2, 1)));
    assert_eq!(place("Criteria"), Some((1, 1)));
}

/// The first figures of a statement can rise like the pages of a list of contents.
#[test]
fn figures_behind_dotted_labels_are_no_pages() {
    let rows = [
        ["Fees", "2", "11", "7"],
        ["Travel", "4", "—", "9"],
        ["Printing", "5", "2.8 years", "12"],
        ["Postage", "9", "6", "14"],
        ["Repairs", "14", "1.2 years", "31"],
        ["Total", "34", "45", "57"],
    ];
    let mut words = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let y = 120.0 + 13.0 * index as f32;
        words.push(word(row[0], 72.0, y, 10.0));
        for dot in 0..30 {
            words.push(word(".", 130.0 + 6.0 * dot as f32, y, 10.0));
        }
        for (text, x) in row[1..].iter().zip([330.0, 400.0, 470.0]) {
            for (at, part) in text.split(' ').enumerate() {
                words.push(word(part, x + 18.0 * at as f32, y, 10.0));
            }
        }
    }
    let document = document(vec![page(1, words)]);
    let table = document.elements.iter().find(|e| e.role == Role::Table);
    let cells = &table.expect("the statement is a table").cells;
    assert!(document.stats.accounted());
    assert_eq!(cells.iter().filter(|c| c.col == 3).count(), 6);
}

/// Four pages of a statement: a head of two lines with the number of the page in
/// Spanish, the column names of a table that goes on, other text on every page.
#[test]
fn a_head_that_runs_over_the_pages_leaves_the_table_its_column_names() {
    let filler = ["alder", "birch", "cedar", "doum", "elm", "fir", "ginkgo"];
    let pages = (0..4u32).map(|n| {
        let mut words = vec![];
        line(&mut words, &["Banco", "del", "Lago"], 72., 60., 9.);
        let count = format!("{}", n + 1);
        line(&mut words, &["Página", &count, "de", "4"], 480., 60., 9.);
        line(&mut words, &["Cuenta", "77-1204"], 72., 72., 9.);
        for (x, name) in [(72., "Fecha"), (220., "Concepto"), (430., "Importe")] {
            line(&mut words, &[name], x, 120., 10.);
            for row in 0..20 {
                let text = match name {
                    "Fecha" => format!("{:02}/{:02}", row + 1, n + 1),
                    "Concepto" => filler[(row + 3 * n as usize) % 7].to_owned(),
                    _ => format!("{}.{:02}", 40 * n as usize + 7 * row, row),
                };
                line(&mut words, &[&text], x, 134. + 14. * row as f32, 10.);
            }
        }
        page(n + 1, words)
    });
    let document = document(pages.collect());
    let of = |page: u32, role: Role| -> Vec<&str> {
        let all = document.elements.iter();
        all.filter(|e| e.page == page && e.role == role)
            .map(|e| e.text.as_str())
            .collect()
    };
    for page in 2..=4 {
        assert_eq!(of(page, Role::PageNumber), [format!("Página {page} de 4")]);
        let head = of(page, Role::Header).join(" ").replace('\n', " ");
        assert_eq!(head, "Banco del Lago Cuenta 77-1204");
        assert!(body_text(&document, page).contains("Importe"));
    }
    // The first page names the bank in its text.
    assert!(body_text(&document, 1).contains("Cuenta 77-1204"));
}

#[test]
fn what_opens_every_page_with_a_number_of_its_own_stays_text() {
    let pages = (0..5u32).map(|n| {
        let mut words = vec![];
        let count = format!("{}", n + 7);
        line(&mut words, &["Exercise", &count], 72., 90., 14.);
        for row in 0..12u32 {
            let text = format!("w{}{}", n, row * 7 + n);
            let y = 120. + 13. * row as f32;
            line(
                &mut words,
                &["solve", &text, "and", "draw", "it"],
                72.,
                y,
                10.,
            );
        }
        page(n + 1, words)
    });
    let document = document(pages.collect());
    for page in 1..=5 {
        let opening = format!("Exercise {}", page + 6);
        assert!(body_text(&document, page).contains(&opening));
    }
}

#[test]
fn a_logo_is_given_once_and_does_not_cut_the_text_at_the_end_of_a_page() {
    let texts = [
        "The seller keeps the title to the goods until the buyer has paid the whole of the",
        "price and all of the costs that arise from the delivery and from the storage of the",
        "goods in the warehouse of the seller or in the warehouse of a carrier named by the",
        "buyer.",
    ];
    let pages: Vec<PageInput> = (1u32..)
        .zip(texts)
        .map(|(number, text)| {
            let mut words = vec![];
            let split: Vec<&str> = text.split(' ').collect();
            line(&mut words, &split, 72., 200., 11.);
            let mut sheet = page(number, words);
            sheet.images = vec![Rect::new(80.0, 40.0, 120.0, 36.0)];
            // The third page shows another picture there.
            sheet.seals = vec![if number == 3 { 8 } else { 7 }];
            sheet
        })
        .collect();
    let document = document(pages);
    let pictures = document.elements.iter().filter(|e| e.role == Role::Picture);
    let given: Vec<bool> = pictures.map(|e| !e.repeated).collect();
    assert_eq!(given, [true, false, true, false]);
    let text = render::markdown(&document, render::RenderOptions::default());
    assert_eq!(text.matches("<!-- picture").count(), 2, "{text}");
    assert!(text.contains("the whole of the price and"), "{text}");
}

/// A justified caption has gaps as wide as those between two columns.
#[test]
fn a_numbered_caption_is_no_row_of_the_table() {
    let mut words = Vec::new();
    // Justified to the width of the table: wide gaps between the words.
    let caption = [
        "TABLE 2:",
        "COMPOSITION OF",
        "THE FOUR",
        "LIPID MIXTURES",
        "IN PERCENT",
    ];
    let mut left = 74.0;
    for text in caption {
        let parts: Vec<&str> = text.split(' ').collect();
        line(&mut words, &parts, left, 86.0, 9.0);
        left = words.last().map_or(left, |w| w.bbox.right()) + 16.0;
    }
    let columns = [74.0, 214.0, 304.0, 394.0];
    let rows = [
        ["Mixture", "Lipid", "Water", "Yield"],
        ["F1", "12.5", "80.1", "61.0"],
        ["F2", "14.0", "78.4", "63.2"],
        ["F3", "15.5", "77.7", "66.9"],
        ["F4", "17.0", "75.2", "64.8"],
    ];
    for (index, texts) in rows.iter().enumerate() {
        for (x, text) in columns.iter().zip(texts) {
            line(&mut words, &[text], *x, 100.0 + 14.0 * index as f32, 9.0);
        }
    }
    let document = document(vec![page(1, words)]);
    assert!(document.stats.accounted());
    let table = document.elements.iter().find(|e| e.role == Role::Table);
    let cells = &table.expect("a table").cells;
    let row = |text: &str| cells.iter().find(|c| c.text == text).map(|c| c.row);
    assert_eq!(row("Mixture"), Some(0));
    assert_eq!(row("F1"), Some(1));
    assert!(cells.iter().all(|c| !c.text.contains("COMPOSITION")));
}
