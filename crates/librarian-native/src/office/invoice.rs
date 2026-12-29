//! An electronic invoice that is an XML file, written out for a reader.
use super::build::{Builder, Grid, GridCell, Rich, letters};
use crate::parse::{Attach, invoice};
use anyhow::{Context, Result};
use base64::Engine;
use librarian_core::layout::{
    Document, Role,
    invoice::{Party, Stated},
};
use std::path::Path;

fn value(field: &Option<Stated>) -> &str {
    field.as_ref().map_or("", |field| &field.value)
}

/// A table without the columns that no row fills.
fn table<const N: usize>(out: &mut Builder, names: &[&str; N], rows: Vec<[Rich; N]>) {
    let filled = |col: &usize| rows.iter().any(|row| !row[*col].is_blank());
    let filled: Vec<usize> = (0..N).filter(filled).collect();
    let count = rows.len() as u32 + 1;
    let head = names.map(Rich::made);
    let mut cells = Vec::new();
    for (row, contents) in std::iter::once(head).chain(rows).enumerate() {
        for (col, content) in contents.into_iter().enumerate() {
            if let Some(at) = filled.iter().position(|own| *own == col) {
                cells.push(GridCell {
                    row: row as u32,
                    col: at as u32,
                    rowspan: 1,
                    colspan: 1,
                    header: row == 0,
                    content,
                });
            }
        }
    }
    if !filled.is_empty() {
        out.table(Grid {
            rows: count,
            cols: filled.len() as u32,
            cells,
        });
    }
}

/// Rows of a name and a value.
fn pairs(out: &mut Builder, names: [&str; 2], rows: &[(&str, &str)]) {
    let rows = rows.iter().filter(|row| !row.1.is_empty());
    let rows: Vec<[Rich; 2]> = rows
        .map(|(name, value)| [Rich::made(*name), Rich::plain(*value)])
        .collect();
    table(out, &names, rows);
}

fn party(out: &mut Builder, name: &str, party: &Party) {
    let mut content = Rich::default();
    let lines = std::iter::once(value(&party.name))
        .chain(party.address.iter().map(String::as_str))
        .chain(party.country.as_deref());
    for line in lines.filter(|line| !line.is_empty()) {
        if !content.text.is_empty() {
            content.text.push('\n');
        }
        content.text.push_str(line);
    }
    if let Some(vat) = &party.vat {
        content.mark("\nVAT number ", &Default::default());
        content.text.push_str(&vat.value);
    }
    if !content.text.is_empty() {
        out.heading(2, Rich::made(name));
        out.add(Role::Paragraph, content);
    }
}

/// `SpecifiedTradePaymentTerms` as "specified trade payment terms".
fn spaced(name: &str) -> String {
    let mut text = String::new();
    let mut before = ' ';
    for c in name.chars() {
        if c.is_uppercase() && before.is_lowercase() {
            text.push(' ');
        }
        before = c;
        text.push(c);
    }
    let words = text.split(' ').map(|word| match word {
        // An abbreviation keeps its capitals.
        word if word.len() > 1 && !word.chars().any(char::is_lowercase) => word.to_owned(),
        word => word.to_lowercase(),
    });
    words.collect::<Vec<_>>().join(" ")
}

pub fn read(path: &Path, attach: Option<Attach<'_>>) -> Result<Document> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let read = invoice::read(&name, &std::fs::read(path)?);
    let read = read.context("it is not an electronic invoice of the kind CII or UBL")?;
    let mut out = Builder::new();
    let mut stated = read.invoice;
    let kind = match stated.kind.as_deref() {
        Some("381" | "261" | "262" | "296" | "308" | "396" | "420" | "458" | "532") => {
            "Credit note"
        }
        Some("384") => "Corrected invoice",
        Some("386") => "Prepayment invoice",
        _ => "Invoice",
    };
    let mut title = Rich::made(kind);
    title.push(" ", &Default::default());
    title.push(value(&stated.number), &Default::default());
    out.heading(1, title);
    let head = [
        ("Kind", stated.kind.as_deref().unwrap_or_default()),
        ("Issued", value(&stated.issued)),
        ("Due", value(&stated.due)),
        ("Currency", stated.currency.as_deref().unwrap_or_default()),
        ("Form", stated.profile.as_deref().unwrap_or_default()),
    ];
    pairs(&mut out, ["Detail", "Value"], &head);
    party(&mut out, "Seller", &stated.seller);
    party(&mut out, "Buyer", &stated.buyer);

    let mut units = 0;
    if !stated.lines.is_empty() {
        out.heading(2, Rich::made("Lines"));
        let names = [
            "No.", "Name", "Quantity", "Unit", "Price", "Tax %", "Amount",
        ];
        let rows = (stated.lines.iter())
            .map(|line| {
                let unit = line.unit.as_deref().unwrap_or_default();
                units += letters(unit);
                [
                    line.number.as_deref().unwrap_or_default(),
                    value(&line.name),
                    value(&line.quantity),
                    unit,
                    value(&line.price),
                    value(&line.tax_rate),
                    value(&line.amount),
                ]
                .map(Rich::plain)
            })
            .collect();
        table(&mut out, &names, rows);
    }
    if !stated.taxes.is_empty() {
        out.heading(2, Rich::made("Taxes"));
        let rows = (stated.taxes.iter())
            .map(|tax| {
                [
                    tax.category.as_deref().unwrap_or_default(),
                    value(&tax.rate),
                    value(&tax.basis),
                    value(&tax.amount),
                ]
                .map(Rich::plain)
            })
            .collect();
        table(&mut out, &["Category", "Tax %", "Basis", "Tax"], rows);
    }
    out.heading(2, Rich::made("Totals"));
    let totals = &stated.totals;
    let rows = [
        ("Sum of the lines", value(&totals.lines)),
        ("Allowances", value(&totals.allowances)),
        ("Charges", value(&totals.charges)),
        ("Total without tax", value(&totals.net)),
        ("Tax", value(&totals.tax)),
        ("Total", value(&totals.gross)),
        ("Prepaid", value(&totals.prepaid)),
        ("Rounding", value(&totals.rounding)),
        ("Amount to pay", value(&totals.payable)),
    ];
    pairs(&mut out, ["Total", "Amount"], &rows);
    if !stated.accounts.is_empty() {
        out.heading(2, Rich::made("Accounts to pay to"));
        for account in &stated.accounts {
            out.item(0, "", Rich::plain(account.value.clone()));
        }
    }
    if !read.others.is_empty() {
        out.heading(2, Rich::made("Other values"));
    }
    for other in &read.others {
        let path: Vec<String> = other.path.iter().map(|name| spaced(name)).collect();
        let mut line = Rich::made(format!("{}: ", path.join(" / ")));
        line.text.push_str(&other.value);
        if !other.notes.is_empty() {
            line.mark(
                &format!(" ({})", other.notes.join(", ")),
                &Default::default(),
            );
        }
        out.item(0, "", line);
    }

    let mut unread = read.packed.len();
    if let Some(attach) = attach {
        for file in &read.packed {
            let clean: String = file.data.split_whitespace().collect();
            let data = base64::engine::general_purpose::STANDARD.decode(clean);
            if let Ok(data) = data {
                attach(&file.name, &data)?;
                unread -= 1;
            }
        }
    }
    if unread > 0 {
        out.finding(crate::parse::unread(unread));
    }
    if let Some(reason) = stated.compare(&[]) {
        out.finding(reason);
    }
    out.source = Some(read.letters + units);
    let mut document = out.finish("xml");
    document.invoice = Some(Box::new(stated));
    Ok(document)
}
