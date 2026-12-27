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
    assert_eq!(b.links[0].amount_cell, [1, 1]);
    assert!(b.links.iter().all(|l| l.relation == Relation::Same));
    // Exchange source heading assignments without moving PDF words.
    // The independent observation is unchanged and both columns disagree.
    v["document"]["elements"][0]["cells"][1]["words"] = json!([2]);
    v["document"]["elements"][0]["cells"][2]["words"] = json!([1]);
    let check = |v: &Value| {
        check_bands(&serde_json::to_vec(v).unwrap(), None)
            .unwrap()
            .tables
            .remove(0)
    };
    let swapped = check(&v);
    assert!(swapped.review.contains("band_conflict"));
    assert!(
        swapped
            .band
            .unwrap()
            .links
            .iter()
            .all(|l| l.relation == Relation::Different)
    );
    v["document"]["elements"][0]["cells"][3]["text"] = json!("42");
    assert_eq!(
        check(&v).band.unwrap().links[0].relation,
        Relation::Incomplete
    );
    assert_eq!(b.unresolved, [8]);
    assert_eq!(b.unpaired_labels, [vec![7]]);
    assert_eq!(t.records[3].cells[1].text, "38");
    v["pages"][0]["rules"] = json!([]);
    assert!(check(&v).review.contains("band_unavailable"));
    assert!(!read(&v).review.contains("band_unavailable"));
    assert!(
        check_bands(&serde_json::to_vec(&v).unwrap(), None)
            .unwrap()
            .tables[0]
            .band
            .is_none()
    );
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
    v["document"]["elements"][0]["cells"][5]["text"] = json!("(212)");
    assert_eq!(read(&v).header_rows, 0);
}

#[test]
fn shared_unit_line_preserves_the_year_and_exact_decimal() {
    let mut v = fixture(&[
        ["In millions", "", ""],
        ["Fiscal year", "2024", "2023"],
        ["", "(in millions)", ""],
        ["A", "2.1", "(3.7)"],
        ["B", "1.0", "4.5"],
        ["Total", "3.1", "0.8"],
    ]);
    let cells = v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap();
    cells.remove(8);
    cells[7]["colspan"] = json!(2);
    for c in cells {
        c["header"] = json!(false);
    }
    let t = read(&v);
    assert_eq!(t.columns[1].path, ["2024", "(in millions)"]);
    assert_eq!(t.columns[2].header_cells, [[1, 2], [2, 1]]);
    assert_eq!(json!(&t.records[3].figures[1])["decimal"], "-3.70");
    assert_eq!(t.checks[0].residuals, ["0", "0"]);
    // The shared note cannot make a missing year interchangeable.
    v["document"]["elements"][0]["cells"][10]["text"] = json!("");
    assert!(read(&v).checks.is_empty());
}

#[test]
fn orphans_and_year_shaped_data_cannot_create_financial_evidence() {
    let mut v = fixture(&[
        ["Account", "", "FY2025"],
        ["Fees", "−$", "100"],
        ["Tax", "$", "18"],
    ]);
    let t = read(&v);
    assert!(t.records[1].figures.is_empty());
    assert!(t.review.contains("unbound_marker"));
    let cells = v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap();
    cells.remove(2);
    cells[1]["text"] = json!("FY2025");
    cells[1]["colspan"] = json!(2);
    let t = read(&v);
    assert_eq!(json!(&t.records[1].figures[0])["decimal"], "-100.00");
    let mut v = fixture(&[
        ["East", "2003", "2014"],
        ["West", "2013", "2016"],
        ["North", "2000", "2001"],
    ]);
    for c in v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap()
    {
        c["header"] = json!(false);
    }
    assert_eq!(read(&v).header_rows, 0);
}

#[test]
fn spanned_caption_survives_outside_the_period_path() {
    let mut v = fixture(&[
        ["Amounts in thousands", "", ""],
        ["", "2025", "2024"],
        ["Cash", "10", "(90)"],
        ["Land", "22", "33"],
    ]);
    let cells = v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap();
    cells.drain(1..3);
    cells[0]["colspan"] = json!(3);
    for c in cells {
        c["header"] = json!(false);
    }
    let t = read(&v);
    assert_eq!(t.header_rows, 2);
    assert_eq!(t.caption_rows, [0]);
    assert!(t.review.contains("inferred_caption"));
    assert_eq!(t.columns[2].header_cells, [[1, 2]]);
    assert_eq!(t.records[0].cells[0].colspan, 3);
    assert_eq!(json!(t.records[2].figures[1])["decimal"], "-90.00");
}

#[test]
fn sign_risk_depends_on_printed_columns() {
    for sign in ["−CHF", "−₹", "−$", "$ -", "–", "－", "($"] {
        let t = read(&fixture(&[["Item", "", "2023"], ["Rent", sign, "82"]]));
        assert!(t.review.contains("unbound_marker"));
        assert!(t.records[1].figures.is_empty());
    }
    let t = read(&fixture(&[
        ["Item", "2025", "2024"],
        ["Rent", "62", "—"],
        ["Fees", "43", "22"],
    ]));
    assert_eq!(t.records[1].figures.len(), 1);
    assert!(!t.records[1].complete_figures);
    assert!(!t.review.contains("unbound_marker"));
}

#[test]
fn a_title_needs_a_spanning_dateline_and_scale() {
    let mut v = fixture(&[
        ["Activity report", "Years ended July 31", ""],
        ["USD in millions", "2025", "2024"],
        ["Wages", "78", "50"],
        ["Rent", "88", "25"],
    ]);
    let cells = v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap();
    cells.remove(2);
    cells[1]["colspan"] = json!(2);
    for c in cells {
        c["header"] = json!(false);
    }
    let t = read(&v);
    assert_eq!(t.columns[2].path, ["Years ended July 31", "2024"]);
    assert!(t.caption_rows.is_empty());
    v["document"]["elements"][0]["cells"][1]["colspan"] = json!(1);
    assert!(read(&v).header_rows < 2);
}

#[test]
fn event_years_differ_from_counts_and_detached_currency_stubs() {
    let t = read(&fixture(&[
        ["Plant", "Year opened", "Units per year"],
        ["East", "2010", "2010"],
        ["West", "2001", "2001"],
        ["USD−", "2015", "2040"],
    ]));
    for i in 1..=2 {
        assert_eq!(t.records[i].figures.len(), 1);
        assert_eq!(t.records[i].figures[0].col, 2);
    }
    assert!(t.records[3].figures.is_empty());
    assert!(t.review.contains("unbound_marker"));
    assert!(t.review.contains("possible_identifier"));
}

#[test]
fn repeated_schedules_keep_context_without_conflating_sums() {
    let mut v = fixture(&[
        ["Item", "2025", "2024"],
        ["East:", "", ""],
        ["Rent", "1", "3"],
        ["Labour", "2", "1"],
        ["Total", "3", "4"],
        ["Sales", "6", "9"],
        ["Fuel", "1", "2"],
        ["Tax", "0", "3"],
        ["West:", "", ""],
        ["Rent", "2", "1"],
        ["Labour", "4", "7"],
        ["Total", "6", "8"],
        ["Sales", "7", "6"],
        ["Fuel", "2", "8"],
        ["Tax", "1", "4"],
    ]);
    let t = read(&v);
    assert_eq!(t.records[7].section_rows, [1]);
    assert_eq!(t.records[12].section_rows, [8]);
    assert!(t.review.contains("repeated_schedule"));
    assert_eq!(t.checks.len(), 2);
    assert_eq!(t.checks[1].first_row, 9);
    v["document"]["elements"][0]["cells"][42]["text"] = json!("Adjustments");
    let t = read(&v);
    assert!(t.records[5].section_rows.is_empty());
    assert!(t.records[12].section_rows.is_empty());
}

#[test]
fn calendar_and_description_boundaries() {
    let t = read(&fixture(&[
        ["Division", "Date opened", "Month-to-date"],
        ["East", "20251201", "1980"],
        ["West", "20240315", "2009"],
    ]));
    for row in &t.records[1..] {
        assert_eq!(row.figures.len(), 1);
        assert_eq!(row.figures[0].col, 2);
    }
    let t = read(&fixture(&[
        ["Item", "Action", "Amount"],
        ["Lease", "Re-up", "2000"],
        ["Parts", "− USDT", "300"],
    ]));
    assert_eq!(t.records[1].figures.len(), 1);
    assert!(t.records[2].figures.is_empty());
}

#[test]
fn stacked_heading_comparison_checks_the_word_sequence() {
    let mut t = read(&fixture(&[
        ["Item", "Dr.", "Cr."],
        ["", "Balance", "Balance"],
        ["Cash", "20", "10"],
    ]));
    t.records[0].cells[1].words = vec![1];
    t.records[1].cells[1].words = vec![4, 5];
    t.records[2].cells[0].words = vec![8];
    t.records[2].cells[1].words = vec![9];
    t.columns[1].header_cells = vec![[0, 1], [1, 1]];
    let check = |heading: &[u32]| bands::relation(&t, &t.records[2].cells[1], &[8], heading);
    assert_eq!(check(&[1, 4, 5]), Relation::Same);
    assert_eq!(check(&[4, 5]), Relation::Same);
    assert_eq!(check(&[1, 5, 4]), Relation::Different);
    assert_eq!(check(&[5, 4]), Relation::Different);
}

#[test]
fn partial_section_coverage_cannot_make_a_repeated_label_unique() {
    let t = read(&fixture(&[
        ["Ledger", "2026", "2025"],
        ["West", "", ""],
        ["Office costs", "200", "300"],
        ["North", "", ""],
        ["Office costs", "20", "30"],
        ["Rent", "22", "33"],
        ["East", "", ""],
        ["Office costs", "14", "21"],
        ["Rent", "1", "6"],
    ]));
    assert!(t.review.contains("ambiguous_section"));
    for i in [2, 4, 7] {
        assert!(t.records[i].section_rows.is_empty());
        assert_eq!(t.records[i].figures.len(), 2);
    }
    assert_eq!(t.records[5].section_rows, [3]);
    assert_eq!(t.records[8].section_rows, [6]);
}

#[test]
fn named_caption_requires_date_alignment_and_body_evidence() {
    let mut v = fixture(&[
        ["Statement of operations:", "", ""],
        ["", "Year ended", ""],
        ["USD in millions", "2024", "2023"],
        ["Sales", "32", "19"],
        ["Rent", "11", "21"],
    ]);
    let cells = v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap();
    cells[4]["colspan"] = json!(2);
    cells.remove(5);
    for c in cells {
        c["header"] = json!(false);
    }
    let t = read(&v);
    assert_eq!(t.caption_rows, [0]);
    assert_eq!(t.columns[2].path, ["Year ended", "2023"]);
    v["document"]["elements"][0]["cells"][13]["text"] = json!("unknown");
    assert!(read(&v).header_rows < 3);
}

#[test]
fn dates_beside_a_merged_stub_keep_both_anchors() {
    let mut v = fixture(&[
        ["Statement ($ in thousands)", "12 months ended", ""],
        ["", "Nov. 30, 2023", "Nov. 30, 2022"],
        ["Income", "", ""],
        ["Fees", "15", "(23)"],
        ["Revenue", "7", "41"],
    ]);
    let cells = v["document"]["elements"][0]["cells"]
        .as_array_mut()
        .unwrap();
    cells.retain(|c| !(c["row"] == 0 && c["col"] == 2 || c["row"] == 1 && c["col"] == 0));
    for cell in cells.iter_mut() {
        cell["header"] = json!(false);
    }
    cells[0]["rowspan"] = json!(2);
    cells[1]["colspan"] = json!(2);
    let t = read(&v);
    assert_eq!(t.header_rows, 2);
    assert_eq!(t.header_source, "inferred");
    assert_eq!(t.columns[1].header_cells, [[0, 1], [1, 1]]);
    assert_eq!(t.columns[2].path, ["12 months ended", "Nov. 30, 2022"]);
    assert_eq!(json!(t.records[3].figures[1])["decimal"], "-23.00");
    for (a, b, expected) in [
        ("2023-10-30", "2022-10-30", 2),
        ("30/11/2023", "30/11/2022", 2),
        ("2023", "2022", 0),
        ("Q1 2023", "Q2 2022", 0),
        ("Phase 1 2023", "Phase 2 2022", 0),
        ("Nov. 30, 2023", "(100)", 0),
        ("Nov. 30, 2023", "", 0),
        ("Nov. 30, 2023", "Nov. 30, 2023", 0),
    ] {
        let mut case = v.clone();
        let cells = &mut case["document"]["elements"][0]["cells"];
        cells[2]["text"] = json!(a);
        cells[3]["text"] = json!(b);
        assert_eq!(read(&case).header_rows, expected, "{a} {b}");
    }
}

#[test]
fn printed_date_conflicts_are_visible_without_moving_money() {
    for (first, second, warning) in [
        ("2024-02-29", "29 février 2024", Some("possible_date_alias")),
        ("03/04/2023", "2023-04-03", Some("possible_date_alias")),
        ("03/04/2023", "04/03/2023", None),
        ("Sep 31 2024", "2024-09-30", Some("invalid_header_date")),
        ("2024-09-30", "2024-09-30", Some("duplicate_header_path")),
        ("Phase 1 2025", "Phase 2 2025", None),
    ] {
        let t = read(&fixture(&[
            ["Account", first, second],
            ["Cash", "120", "130"],
            ["Debt", "(30)", "(60)"],
            ["Total", "90", "70"],
        ]));
        for reason in [
            "possible_date_alias",
            "invalid_header_date",
            "duplicate_header_path",
        ] {
            assert_eq!(
                t.review.contains(reason),
                warning == Some(reason),
                "{first} {second}"
            );
        }
        assert_eq!(t.columns[1].path, [first]);
        assert_eq!(t.columns[2].header_cells, [[0, 2]]);
        assert_eq!(json!(t.records[2].figures[1])["decimal"], "-60.00");
        assert_eq!(t.checks[0].residuals, ["0", "0"]);
    }
    let cols = ["Credit", "Debit"]
        .into_iter()
        .enumerate()
        .map(|(i, parent)| Column {
            col: i as u32,
            path: vec![
                parent.to_owned(),
                ["2024-03-31", "31 marzo 2024"][i].to_owned(),
            ],
            header_cells: vec![[0, i as u32], [1, i as u32]],
            inferred_cells: Vec::new(),
        })
        .collect::<Vec<_>>();
    let mut review = BTreeSet::new();
    review_paths(&cols, &mut review);
    assert!(review.is_empty());
}

#[test]
fn repeated_parents_require_the_same_complete_period_cycle() {
    let mut v = fixture(&[
        ["Region", "Gross", "Gross"],
        ["Year", "2023", "2022"],
        ["Fees", "130", "100"],
        ["Costs", "30", "10"],
    ]);
    let t = &mut v["document"]["elements"][0];
    t["cols"] = json!(5);
    let cells = t["cells"].as_array_mut().unwrap();
    for (i, text) in ["Net", "Net", "2023", "2022", "90", "80", "15", "8"]
        .into_iter()
        .enumerate()
    {
        let mut cell = cells[3 * (i / 2) + 1].clone();
        cell["col"] = json!(3 + i % 2);
        cell["text"] = json!(text);
        cells.push(cell);
    }
    cells.sort_by_key(|c| (c["row"].as_u64(), c["col"].as_u64()));
    let t = read(&v);
    assert_eq!(t.header_rows, 2);
    assert_eq!(t.columns[4].path, ["Net", "2022"]);
    assert_eq!(t.columns[4].header_cells, [[0, 4], [1, 4]]);
    assert!(t.columns[4].inferred_cells.is_empty());
    for (idx, value) in [(5, "Capital"), (8, "2021"), (4, "Sales"), (9, "2023")] {
        let mut case = v.clone();
        case["document"]["elements"][0]["cells"][idx]["text"] = json!(value);
        assert_eq!(read(&case).header_rows, 1, "{idx} {value}");
    }
}
