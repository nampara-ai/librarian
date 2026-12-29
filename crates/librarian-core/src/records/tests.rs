use super::*;
use serde_json::{Value, json};

fn fixture(rows: &[[&str; 3]]) -> Value {
    let bbox = json!({"x":0, "y":0, "w":1, "h":1});
    let mut cells = vec![];
    for (r, row) in rows.iter().enumerate() {
        for (c, text) in row.iter().enumerate() {
            cells.push(json!({"row":r, "col":c, "header":r==0, "text":text, "bbox":bbox}));
        }
    }
    json!({
        "source_blake3": "0".repeat(64),
        "document":{
          "format":"html","schema":layout::SCHEMA,
          "pages":[{"number":1,"width":0,"height":0,"words":12,"tier":"deterministic"}],
          "elements":[{"page":1,"id":"e0","order":0,"role":"table","text":"",
            "bbox":bbox,"bold":false,"font_size":0,"origin":"native","confidence":1.0,
            "rows":rows.len(),"cols":3,"cells":cells}],
          "stats":layout::Stats{pages:1,elements:1,words:12,..Default::default()},
          "routing":[]
        }
    })
}

fn read(v: &Value) -> Table {
    project(&serde_json::to_vec(v).unwrap(), None)
        .unwrap()
        .tables
        .remove(0)
}

#[test]
fn colliding_years_keep_their_anchors_and_body() {
    let table = read(&fixture(&[
        ["Account", "2024", "2024"],
        ["Cash", "2024", "2025"],
        ["Debt", "($2,001.03)", "−7.22"],
        ["Total", "22.97", "2017.78"],
    ]));
    assert_eq!(table.header_rows, 1);
    assert!(table.review.contains("duplicate_header_path"));
    assert_ne!(table.columns[1].header_cells, table.columns[2].header_cells);
    assert_eq!(table.records[2].cells[1].text, "($2,001.03)");
    assert_eq!(json!(table.records[2].figures[0])["decimal"], "-2001.03");
    assert_eq!(table.checks[0].residuals, ["0", "0"]);
}

#[test]
fn swaps_require_one_explanation_in_comparable_periods() {
    let mut rows = [
        ["Account", "2024", "2025"],
        ["A", "200", "100"],
        ["B", "250", "220"],
        ["Total", "350", "420"],
    ];
    let t = read(&fixture(&rows));
    let check = &t.checks[0];
    assert_eq!(check.residuals, ["10000", "-10000"]);
    assert_eq!(check.possible_swap.as_ref().unwrap().row, 1);
    assert_eq!(t.records[1].cells[1].text, "200");
    rows[0] = ["Account", "2024 USD", "2025 EUR"];
    assert!(read(&fixture(&rows)).checks[0].possible_swap.is_none());
    rows[0] = ["Account", "2024", "2025"];
    rows[2] = ["B", "150", "50"];
    rows[3] = ["Total", "250", "250"];
    assert!(read(&fixture(&rows)).checks[0].possible_swap.is_none());
    for unsupported in ["3.33%", "2,15", "(50", "-", ""] {
        rows[2][2] = unsupported;
        let t = read(&fixture(&rows));
        assert!(t.checks.is_empty());
        assert!(t.review.contains("total_unchecked"));
    }
}

#[test]
fn structural_errors_and_stale_bytes_fail_closed() {
    let v = fixture(&[["Account", "2024", "2025"], ["Cash", "100", "200"]]);
    let mut bytes = serde_json::to_vec(&v).unwrap();
    let pin = blake3::hash(&bytes).to_hex();
    assert!(project(&bytes, Some(&pin)).is_ok());
    bytes.push(b'\n');
    assert!(project(&bytes, Some(&pin)).is_err());
    for field in ["rowspan", "colspan"] {
        let mut bad = v.clone();
        bad["document"]["elements"][0]["cells"][0][field] = json!(2);
        assert!(project(&serde_json::to_vec(&bad).unwrap(), None).is_err());
    }
    let mut bad = v.clone();
    bad["document"]["elements"][0]["cols"] = json!(u32::MAX);
    assert!(project(&serde_json::to_vec(&bad).unwrap(), None).is_err());
    let mut bad = v;
    for i in [0, 1] {
        bad["document"]["elements"][0]["cells"][i]["words"] = json!([1]);
    }
    assert!(project(&serde_json::to_vec(&bad).unwrap(), None).is_err());
}

#[test]
fn a_closing_parenthesis_must_belong_to_the_same_number() {
    let mut v = fixture(&[
        ["Item", "2024", ""],
        ["Debit", "($2,017", ")"],
        ["Credit", "23", ""],
    ]);
    let t = read(&v);
    assert_eq!(t.columns[2].inferred_cells, [[0, 1]]);
    assert_eq!(json!(t.records[1].figures[0])["decimal"], "-2017.00");
    assert_eq!(t.records[1].figures[0].parts, [1, 2]);
    v["document"]["elements"][0]["cells"][8]["text"] = json!("19");
    let t = read(&v);
    assert!(t.columns[2].inferred_cells.is_empty());
    assert!(t.records[1].figures.is_empty());
}

#[test]
fn an_off_baseline_amount_stays_unresolved() {
    let entries = [
        ["Item", "Debit", "Credit"],
        ["A", "13", ""],
        ["B", "", "16"],
        ["C", "38", ""],
        ["D", "", "19"],
    ];
    let mut v = fixture(&entries);
    let mut words = vec![];
    for (row, values) in entries.iter().enumerate() {
        for (col, text) in values.iter().enumerate() {
            if text.is_empty() {
                continue;
            }
            let id = words.len();
            let y = 20. + 20. * row as f32 + if *text == "38" { 6. } else { 0. };
            words.push(layout::Word {
                text: text.to_string(),
                size: 10.,
                baseline: y,
                bbox: layout::Rect::new(5. + 40. * col as f32, y - 7., 20., 7.),
                ..Default::default()
            });
            v["document"]["elements"][0]["cells"][3 * row + col]["words"] = json!([id]);
        }
    }
    let rules: Vec<_> = (0..4)
        .map(|i| layout::Rect::new(40. * i as f32, 0., 0., 125.))
        .collect();
    v["document"]["format"] = json!("pdf");
    v["document"]["pages"][0]["words"] = json!(words.len());
    v["document"]["stats"]["words"] = json!(words.len());
    v["pages"] = json!([{"number":1,"words":words,"rules":rules}]);
    let t = check_bands(&serde_json::to_vec(&v).unwrap(), None)
        .unwrap()
        .tables
        .remove(0);
    let b = t.band.unwrap();
    assert_eq!(b.links.len(), 3);
    assert_eq!(b.unresolved, [8]);
    assert_eq!(b.unpaired_labels, [vec![7]]);
    assert_eq!(t.records[3].cells[1].text, "38");
    v["pages"][0]["rules"] = json!([]);
    assert!(
        check_bands(&serde_json::to_vec(&v).unwrap(), None)
            .unwrap()
            .tables[0]
            .band
            .is_none()
    );
}

#[test]
fn a_name_that_may_reach_further_is_sent_to_review() {
    // The left edge and width of the first name, and the columns it was given.
    let unclear = |x: u32, w: u32, colspan: u32| {
        let mut v = fixture(&[["", "2024", ""], ["Item", "Cost", "Value"], ["A", "7", "9"]]);
        let cells = &mut v["document"]["elements"][0]["cells"];
        cells[1]["bbox"] = json!({"x":x, "y":10, "w":w, "h":8});
        cells[1]["colspan"] = json!(colspan);
        for at in 3..6 {
            cells[at]["header"] = json!(true);
        }
        if colspan == 2 {
            cells.as_array_mut().unwrap().remove(2);
        }
        for (at, x) in [(4, 100), (5, 200)] {
            cells[at - (colspan as usize - 1)]["bbox"] = json!({"x":x, "y":20, "w":30, "h":8});
        }
        let table = read(&v);
        assert_eq!(table.columns[1].path, ["2024", "Cost"]);
        table.review.contains("uncertain_header_span")
    };
    assert!(!unclear(105, 20, 1));
    assert!(unclear(150, 20, 1));
    assert!(!unclear(150, 20, 2));
}

#[test]
fn stack_requires_independent_periods_and_numeric_body() {
    let mut v = fixture(&[
        ["", "", "Closing"],
        ["Unit", "2025(a)", "2024(b)"],
        ["A", "120", "410"],
        ["B", "230", "329"],
    ]);
    let cells = &mut v["document"]["elements"][0]["cells"];
    for cell in cells.as_array_mut().unwrap() {
        cell["header"] = json!(false);
    }
    let t = read(&v);
    assert_eq!(t.header_rows, 2);
    assert_eq!(t.columns[2].path, ["Closing", "2024(b)"]);
    assert_eq!(t.columns[2].header_cells, [[0, 2], [1, 2]]);
    // Different note letters alone must not turn one year into two.
    v["document"]["elements"][0]["cells"][5]["text"] = json!("2025(b)");
    assert_eq!(read(&v).header_rows, 0);
    v["document"]["elements"][0]["cells"][5]["text"] = json!("2024");
    assert_eq!(read(&v).header_rows, 0);
    v["document"]["elements"][0]["cells"][5]["text"] = json!("(212)");
    assert_eq!(read(&v).header_rows, 0);
}

#[test]
fn a_units_cell_a_printed_dash_and_a_lone_label_keep_the_amounts_beside_them() {
    let rows = [
        ["", "Revenue", "Expense"],
        ["", "(in millions)", ""],
        ["Regions", "", ""],
        ["North", "$ —", "(3.1)"],
        ["South", "12", "7"],
    ];
    let mut v = fixture(&rows);
    let cells = v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap();
    // The units are one cell under both headings.
    cells.remove(5);
    cells[4]["colspan"] = json!(2);
    for c in &mut cells[3..5] {
        c["header"] = json!(true);
    }
    let table = read(&v);
    assert_eq!(table.columns[2].path, ["Expense", "(in millions)"]);
    let amounts = |r: usize| {
        let figures = json!(table.records[r].figures);
        let figures = figures.as_array().unwrap().iter();
        figures
            .map(|f| (f["col"].clone(), f["decimal"].clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(amounts(3), [(json!(2), json!("-3.10"))]);
    assert_eq!(
        amounts(4),
        [(json!(1), json!("12.00")), (json!(2), json!("7.00"))]
    );
    assert!(table.review.contains("inferred_section"));
    assert_eq!(table.records[3].section_rows, [2]);
    // The second half of a label printed on two lines is no section.
    let cells = v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap();
    cells[8]["text"] = json!("and north");
    let table = read(&v);
    assert!(!table.review.contains("inferred_section"));
    assert!(table.records[3].section_rows.is_empty());
}

#[test]
fn a_total_below_an_exception_of_units_is_checked_on_the_printed_numbers() {
    let units = "(in millions, except per share amounts)";
    let mut rows = [
        ["", "2023", "2024"],
        ["", units, units],
        ["Products", "11.5", "12.5"],
        ["Services", "(1.5)", "(2.5)"],
        ["Total", "10.0", "10.0"],
        ["Earnings per share", "1.20", "1.25"],
    ];
    let below = |rows: &[[&str; 3]], shared: bool| {
        let mut v = fixture(rows);
        let cells = v["document"]["elements"][0]["cells"]
            .as_array_mut()
            .unwrap();
        for c in &mut cells[3..6] {
            c["header"] = json!(true);
        }
        if shared {
            cells.remove(5);
            cells[4]["colspan"] = json!(2);
        }
        read(&v)
    };
    let table = below(&rows, false);
    assert_eq!(table.checks[0].residuals, ["0", "0"]);
    assert!(!table.review.contains("mixed_units"));
    // Without a total that adds up the unit of these rows stays open.
    rows[4][2] = "11.0";
    let table = below(&rows, false);
    assert!(table.review.contains("total_disagrees") && table.review.contains("mixed_units"));
    // One line shared by a year and the numbers of the notes.
    rows[0][1] = "Note";
    let table = below(&rows, true);
    for record in &table.records[2..] {
        let columns: Vec<u32> = record.figures.iter().map(|f| f.col).collect();
        assert_eq!(columns, [2], "the number of a note is no amount");
    }
    assert!(table.checks.is_empty() && table.review.contains("mixed_units"));
}

#[test]
fn a_sum_ties_a_total_to_rows_that_its_name_does_not() {
    let mut rows = [
        ["Assets", "2024", "2025"],
        ["Listed", "2,706", "3,401"],
        ["Cleared", "1,746", "67,815"],
        ["Total equity", "4,452", "71,216"],
        ["Cleared", "1,787", "1,271"],
        ["Bilateral", "9,650", "11,554"],
        ["Total credit", "11,437", "12,825"],
    ];
    let t = read(&fixture(&rows));
    assert_eq!(t.checks.len(), 2);
    assert!(!t.review.contains("total_unchecked"));
    // A sum that is wrong may have other rows: it is no finding.
    rows[6][2] = "12,852";
    let t = read(&fixture(&rows));
    assert_eq!(t.checks.len(), 1);
    assert!(t.review.contains("total_unchecked") && !t.review.contains("total_disagrees"));
}
