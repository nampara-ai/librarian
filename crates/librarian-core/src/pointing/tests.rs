//! What must hold for every document: a value is print of the page, an empty
//! place stays empty, and a record is not made up from two rows.
use super::*;
use crate::layout::{PageInput, Word, reconstruct};
use serde_json::json;

/// Lines of (x, text) set 20 points apart.
fn page(number: u32, lines: &[&[(f32, &str)]]) -> PageInput {
    let mut page = PageInput {
        number,
        width: 612.,
        height: 792.,
        ..PageInput::default()
    };
    for (n, line) in lines.iter().enumerate() {
        let baseline = 80. + 20. * n as f32;
        for (left, text) in *line {
            let mut x = *left;
            for part in text.split_whitespace() {
                let w = part.chars().count() as f32 * 5.;
                page.words.push(Word {
                    text: part.into(),
                    bbox: Rect::new(x, baseline - 7., w, 7.),
                    size: 10.,
                    baseline,
                    line: n as u32,
                    confidence: 1.,
                    ..Word::default()
                });
                x += w + 2.8;
            }
        }
    }
    page.text_chars = page.words.iter().map(|w| w.text.len() as u32).sum();
    page
}

fn read(pages: Vec<PageInput>, schema: &str) -> Report {
    with(pages, &read_shape(schema).unwrap())
}

fn with(pages: Vec<PageInput>, shape: &Field) -> Report {
    let input = DocumentInput {
        format: "pdf".into(),
        fonts: vec![layout::Font::default()],
        pages,
        outline: vec![],
    };
    let document = reconstruct(&input);
    let report = fill(
        &input,
        &document,
        &[],
        "",
        &Task {
            shape,
            chooser: &Weights::default(),
            certain: CERTAIN,
            record: false,
            taught: &[],
        },
    )
    .unwrap();
    let print = |p: &PageInput| (p.number, p.words.iter().map(|w| w.text.clone()).collect());
    assert_eq!(
        unsourced(&report, &input.pages.iter().map(print).collect()),
        0,
        "every value is print of its page"
    );
    report
}

fn status<'a>(report: &'a Report, path: &str) -> &'a Status {
    &report
        .fields
        .iter()
        .find(|f| f.path == path)
        .unwrap()
        .status
}

#[test]
fn a_caption_without_a_value_stays_empty_and_its_neighbor_keeps_its_own() {
    let report = read(
        vec![page(
            1,
            &[
                &[(60., "Invoice Number:"), (170., "INV-2204")],
                &[(60., "Purchase Order:")],
                &[(60., "Invoice Date:"), (170., "March 4, 2026")],
                &[(60., "Due Date:")],
                &[(60., "Total Due:"), (170., "$ 1,427.50")],
                &[(60., "Freight:"), (170., "included")],
            ],
        )],
        r#"{"type": "object", "properties": {
            "invoice_number": {"type": "string"}, "purchase_order": {"type": ["string", "null"]},
            "invoice_date": {"type": "string", "format": "date"},
            "due_date": {"type": "string", "format": "date"},
            "total_due": {"type": "number"}, "freight": {"type": "number"},
            "tax_id": {"type": "string"}}}"#,
    );
    assert_eq!(report.data["invoice_number"], "INV-2204");
    assert_eq!(report.data["total_due"], 1427.5);
    assert_eq!(report.data["invoice_date"], "2026-03-04");
    for empty in ["purchase_order", "due_date", "freight", "tax_id"] {
        assert_eq!(report.data[empty], Value::Null, "{empty}");
        assert_ne!(*status(&report, &format!("/{empty}")), Status::Found);
    }
}

#[test]
fn answers_printed_side_by_side_count_only_with_a_mark() {
    let schema = r#"{"type": "object", "properties": {
        "commercial_well": {"type": "boolean"}, "amended_permit": {"type": "boolean"}}}"#;
    let report = read(
        vec![page(
            1,
            &[
                &[(60., "Commercial well"), (200., "☐ Yes ☒ No")],
                &[(60., "Amended permit"), (200., "☐ Yes ☐ No")],
            ],
        )],
        schema,
    );
    assert_eq!(report.data["commercial_well"], false);
    assert_eq!(report.data["amended_permit"], Value::Null);
}

#[test]
fn rows_go_on_over_the_page_and_empty_cells_stay_empty() {
    let head: &[(f32, &str)] = &[
        (60., "Item"),
        (240., "Qty"),
        (320., "Unit Price"),
        (440., "Amount"),
    ];
    let report = read(
        vec![
            page(
                1,
                &[
                    head,
                    &[
                        (60., "Blue pump"),
                        (240., "2"),
                        (320., "40.00"),
                        (440., "80.00"),
                    ],
                    &[(60., "Steel valve"), (320., "12.50"), (440., "62.50")],
                    &[
                        (60., "Flexible cable"),
                        (240., "7"),
                        (320., "3.10"),
                        (440., "21.70"),
                    ],
                    &[
                        (60., "Labor"),
                        (240., "3"),
                        (320., "95.00"),
                        (440., "285.00"),
                    ],
                ],
            ),
            page(
                2,
                &[
                    head,
                    &[
                        (60., "Spare bracket"),
                        (240., "9"),
                        (320., "4.00"),
                        (440., "36.00"),
                    ],
                    &[
                        (60., "Drain hose"),
                        (240., "4"),
                        (320., "6.25"),
                        (440., "25.00"),
                    ],
                    &[
                        (60., "Travel"),
                        (240., "1"),
                        (320., "30.00"),
                        (440., "30.00"),
                    ],
                ],
            ),
        ],
        r#"{"items": [{"description": "", "quantity": 1, "unit_price": 1.5, "amount": 1.5}]}"#,
    );
    let items = report.data["items"].as_array().unwrap();
    assert_eq!(items.len(), 7);
    assert_eq!(items[1]["quantity"], Value::Null);
    assert_eq!(items[1]["amount"], 62.5);
    assert_eq!(items[4]["description"], "Spare bracket");
    assert_eq!(items[6]["amount"], 30.);
}

#[test]
fn a_file_without_positions_names_the_element_and_the_cell() {
    let cell = |row: u32, col: u32, text: &str| json!({"row": row, "col": col, "text": text, "bbox": {"x": 0.0, "y": 0.0, "w": 0.0, "h": 0.0}});
    let rows = [
        ["Item", "Amount"],
        ["Blue pump", "80.00"],
        ["Labor", "285.00"],
    ];
    let cells: Vec<Value> = rows
        .iter()
        .enumerate()
        .flat_map(|(r, row)| {
            row.iter()
                .enumerate()
                .map(move |(c, t)| cell(r as u32, c as u32, t))
        })
        .collect();
    let element = |id: &str, role: &str, text: &str, order: u32| {
        json!({"id": id, "page": 1, "role": role, "text": text, "order": order,
            "bbox": {"x": 0.0, "y": 0.0, "w": 0.0, "h": 0.0}, "font_size": 10.0,
            "origin": "native", "confidence": 1.0})
    };
    let mut table = element("e1", "table", "", 1);
    table["cells"] = cells.into();
    table["rows"] = 3.into();
    table["cols"] = 2.into();
    let mut document = serde_json::to_value(reconstruct(&DocumentInput::default())).unwrap();
    document["elements"] = json!([
        element("e0", "paragraph", "Invoice Number: INV-7", 0),
        table
    ]);
    document["stats"]["elements"] = 2.into();
    let layout = json!({"source_blake3": "", "document": document}).to_string();
    let shape = read_shape("invoice number, items.item, items.amount").unwrap();
    let report = extract(
        layout.as_bytes(),
        &shape,
        &Weights::default(),
        CERTAIN,
        false,
        &[],
    )
    .unwrap();
    assert_eq!(report.data["invoice number"], "INV-7");
    assert_eq!(report.data["items"][1]["amount"], "285.00");
    let said = |path: &str| report.fields.iter().find(|f| f.path == path).unwrap();
    assert_eq!(said("/invoice number").element.as_deref(), Some("e0"));
    assert_eq!(said("/items/1/amount").element.as_deref(), Some("e1"));
    assert_eq!(said("/items/1/amount").cell, Some([2, 1]));
    assert!(report.fields.iter().all(|f| f.bbox.is_none()));
}

#[test]
fn a_key_names_the_number_that_the_form_prints() {
    let item = |name: &str| {
        let (n, rest) = number::named(name);
        (n.item.unwrap_or_default(), n.part.unwrap_or_default(), rest)
    };
    let said = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
    assert_eq!(item("sec3_l7_tolerance"), said("7", "3", "tolerance"));
    assert_eq!(item("box_9b_gain"), said("9b", "", "gain"));
    assert_eq!(item("address_line_1"), said("", "", "address_line_1"));
    // The words of the captions are alike; the numbers tell them apart.
    let report = read(
        vec![page(
            1,
            &[
                &[(60., "SECTION III"), (200., "OPERATIONS")],
                &[(60., "1. Water received during period"), (400., "500")],
                &[(60., "2. Water received from others"), (400., "36")],
                &[(60., "3. Water received and returned"), (400., "17")],
                &[(60., "SECTION IV"), (200., "STORAGE")],
                &[(60., "1. Water in storage"), (400., "47")],
                &[(60., "2. Water skimmed"), (400., "13")],
            ],
        )],
        "sec3_l2_water, sec3_l3_water, sec4_l1_water, sec4_l2_skimmed",
    );
    assert_eq!(
        report.data,
        json!({"sec3_l2_water": "36", "sec3_l3_water": "17", "sec4_l1_water": "47", "sec4_l2_skimmed": "13"})
    );
}

#[test]
fn a_table_that_crosses_items_with_years_gives_a_record_per_cell() {
    let line = |a, b, c| [(60., a), (300., b), (420., c)];
    let rows = [
        line("Item", "2021", "2022"),
        line("Revenue", "1,250", "1,300"),
        line("Expenses", "900", "(950)"),
        line("Net income", "350", "350"),
        line("Total assets", "7,400", "7,900"),
    ];
    let lines: Vec<&[(f32, &str)]> = rows.iter().map(|r| &r[..]).collect();
    let report = read(
        vec![page(1, &lines)],
        "figures.item, figures.year, figures.amount",
    );
    let list = report.data["figures"].as_array().expect("a list");
    assert_eq!(list.len(), 8);
    assert_eq!(
        list[3],
        json!({"item": "Expenses", "year": "2022", "amount": "(950)"})
    );
}

#[test]
fn a_corrected_document_teaches_the_caption_that_the_schema_does_not_know() {
    let lines = |number: &'static str, sum: &'static str| {
        vec![page(
            1,
            &[
                &[(60., "Aktenzeichen:"), (200., number)],
                &[(60., "Bezeichnung"), (300., "Wert")],
                &[(60., "Schrauben"), (300., sum)],
                &[(60., "Muttern"), (300., "12,75")],
                &[(60., "Scheiben"), (300., "3,20")],
            ],
        )]
    };
    let text = "case, parts.name, parts.price";
    assert_eq!(
        read(lines("K-4711", "88,10"), text).data["case"],
        Value::Null
    );
    let pages = lines("K-1200", "41,30");
    let input = DocumentInput {
        format: "pdf".into(),
        fonts: vec![layout::Font::default()],
        pages,
        outline: vec![],
    };
    let document = reconstruct(&input);
    let (_, seen) = look(&input, &document, &[]);
    let data = json!({"case": "K-1200", "parts": [
        {"name": "Schrauben", "price": "41,30"}, {"name": "Muttern", "price": "12,75"},
        {"name": "Scheiben", "price": "3,20"}]});
    let mut shape = read_shape(text).unwrap();
    learn::teach(&mut shape, &[(0, vec![&data])], &[seen]);
    let report = with(lines("K-4711", "88,10"), &shape);
    assert_eq!(report.data["case"], "K-4711");
    assert_eq!(
        report.data["parts"][0],
        json!({"name": "Schrauben", "price": "88,10"})
    );
}

#[test]
fn a_quoted_sentence_with_blanks_is_read_blank_by_blank() {
    let schema = r#"{"type": "object", "properties": {
        "miles": {"type": "number", "description": "First blank of 'located ____ miles in a ____ direction from ____, the nearest town'"},
        "direction": {"type": "string", "description": "In the sentence 'located ____ miles in a ____ direction from ____, the nearest town'"},
        "town": {"type": "string", "description": "In '____ direction from ____, the nearest town'"}}}"#;
    let report = read(
        vec![page(
            1,
            &[
                &[(
                    60.,
                    "5. This well is located 12.5 miles in a North direction from",
                )],
                &[(60., "Leakey, Texas the nearest town in the county.")],
            ],
        )],
        schema,
    );
    assert_eq!(
        report.data,
        json!({"miles": 12.5, "direction": "North", "town": "Leakey, Texas"})
    );
}

#[test]
fn a_corrected_copy_of_a_form_shows_where_the_values_stand() {
    let form = |owner: &'static str, acres: &'static str, well: &'static str| {
        let head = [(60., "State of Franklin"), (300., "Division of Mines")];
        let two = [
            (60., "Return this sheet before October"),
            (330., "Approved print 1977"),
        ];
        let three = [
            (60., "Holder"),
            (110., owner),
            (330., "Extent"),
            (380., acres),
        ];
        let four = [
            (60., "Borehole"),
            (110., well),
            (330., "Stamp of the office"),
        ];
        let five = [(60., "False statements carry penalties under chapter nine")];
        let lines: Vec<&[(f32, &str)]> = vec![&head, &two, &three, &four, &five];
        vec![page(1, &lines)]
    };
    let make = |pages| DocumentInput {
        format: "pdf".into(),
        fonts: vec![layout::Font::default()],
        pages,
        outline: vec![],
    };
    let text = "licensee, surface, code";
    let mut shape = read_shape(text).unwrap();
    let old = make(form("Orla Finch", "160", "K-7"));
    let example = Example {
        layout: serde_json::to_vec(&json!({
            "source_blake3": "", "document": reconstruct(&old), "pages": old.pages, "fonts": old.fonts
        }))
        .unwrap(),
        data: json!({"licensee": "Orla Finch", "surface": "160", "code": "K-7"}),
    };
    let taught = teach(&mut shape, &[example], &Weights::default()).unwrap();
    // The captions that were learned are taken away, so only the places are left.
    let shape = read_shape(text).unwrap();
    let new = make(form("Ambrose Lindqvist", "2,480", ""));
    let document = reconstruct(&new);
    let report = fill(
        &new,
        &document,
        &[],
        "",
        &Task {
            shape: &shape,
            chooser: &Weights::default(),
            certain: CERTAIN,
            record: false,
            taught: &taught,
        },
    )
    .unwrap();
    assert_eq!(
        report.data,
        json!({"licensee": "Ambrose Lindqvist", "surface": "2,480", "code": null})
    );
}
