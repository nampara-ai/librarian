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
