pub mod archive;
mod build;
mod charset;
mod compound;
mod delimited;
mod doc;
mod docx;
mod draft;
mod drawing;
mod enclosed;
mod epub;
mod escher;
mod flat;
mod format;
mod html;
mod invoice;
mod mail;
mod markup;
mod math;
mod msg;
mod numbering;
mod odf;
mod order;
mod package;
mod ppt;
mod pptx;
mod rtf;
mod sheet;
mod styles;
mod tnef;
mod xls;
mod xlsb;
mod xlsx;

use crate::parse::Attach;
use anyhow::{Result, bail};
pub use build::letters;
use compound::Compound;
use librarian_core::layout::Document;
use package::Package;
use std::{collections::HashMap, io::Read, path::Path};

pub const FORMATS: &[&str] = &[
    "docx", "docm", "dotx", "dotm", "pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "xlsx", "xlsm",
    "xltx", "xltm", "xlsb", "doc", "dot", "rtf", "ppt", "pps", "pot", "xls", "xlt", "html", "htm",
    "xhtml", "epub", "eml", "msg", "odt", "ott", "odm", "ods", "ots", "odp", "otp", "odg", "otg",
    "fodt", "fods", "fodp", "fodg", "csv", "tsv", "txt",
];

pub const COLLECTIONS: &[&str] = &["zip", "mbox"];

pub fn supported(extension: &str) -> bool {
    FORMATS.contains(&extension)
}

pub fn parse(path: &Path, attach: Option<Attach<'_>>, marked: bool) -> Result<Document> {
    let mut head = Vec::new();
    std::fs::File::open(path)?
        .take(4096)
        .read_to_end(&mut head)?;
    if compound::is(&head) {
        return older(&Compound::new(std::fs::read(path)?)?, attach, marked);
    }
    let named = crate::extract::format(path);
    if named == "mbox" {
        return archive::mailbox(path, attach);
    }
    if head.starts_with(b"PK") {
        if named == "zip" {
            return archive::zipped(path, attach);
        }
        let mut document = opened(Package::open(path)?, marked)?;
        let found = enclosed::within(&mut Package::open(path)?);
        embedded(found, &mut document, attach)?;
        return Ok(document);
    }
    if rtf::is(&head) {
        return rtf::read(&std::fs::read(path)?, marked);
    }
    if odf::is(&head) {
        return odf::flat(&charset::text(&std::fs::read(path)?, None));
    }
    if let Some(package) = flat::package(path, &head)? {
        return opened(package, marked);
    }
    if matches!(head.as_slice(), [9, 0 | 2 | 4, ..]) {
        bail!("it was written by an Excel version older than 5.0; save it as .xlsx");
    }
    match named.as_str() {
        "html" | "htm" | "xhtml" => web(path),
        "eml" => mail::read(path, attach),
        "csv" => delimited::read(&std::fs::read(path)?, b',', "csv"),
        "tsv" => delimited::read(&std::fs::read(path)?, b'\t', "tsv"),
        "txt" => Ok(delimited::text(&std::fs::read(path)?)),
        "xml" => invoice::read(path, attach),
        "doc" | "xls" | "xlt" | "ppt" if html::is(&head) => web(path),
        _ => bail!("it is damaged or not a document of the kind its name says"),
    }
}

fn ending(part: &str, data: &[u8]) -> String {
    if let Ok(format) = image::guess_format(data) {
        return format.extensions_str()[0].to_owned();
    }
    let known: [(usize, &[u8], &str); 6] = [
        (40, b" EMF", "emf"),
        (0, &[0xd7, 0xcd, 0xc6, 0x9a], "wmf"),
        (0, &[1, 0, 9, 0], "wmf"),
        (0, b"VCLMTF", "svm"),
        (0, b"%PDF", "pdf"),
        (0, b"<svg", "svg"),
    ];
    if let Some((_, _, ending)) = known
        .iter()
        .find(|(at, mark, _)| data.get(*at..).is_some_and(|rest| rest.starts_with(mark)))
    {
        return (*ending).to_owned();
    }
    let named = part.rsplit_once('.').map_or("", |(_, ending)| ending);
    if (1..=4).contains(&named.len()) && named.chars().all(|c| c.is_ascii_alphanumeric()) {
        named.to_ascii_lowercase()
    } else {
        "bin".to_owned()
    }
}

pub fn pictures(
    path: &Path,
    document: &mut Document,
    mut keep: Option<crate::parse::Keep<'_>>,
) -> Result<()> {
    let mut package = keep.as_ref().and_then(|_| Package::open(path).ok());
    let mut kept: HashMap<String, String> = HashMap::new();
    for element in &mut document.elements {
        let Some(part) = element.image_asset.take() else {
            continue;
        };
        let (Some(package), Some(keep)) = (&mut package, &mut keep) else {
            continue;
        };
        if !kept.contains_key(&part)
            && let Ok(Some(data)) = package.bytes(&part)
            && !data.is_empty()
        {
            let place = keep(element.page, &ending(&part, &data), &data)?;
            kept.insert(part.clone(), place);
        }
        element.image_asset = kept.get(&part).cloned();
    }
    Ok(())
}

fn embedded(
    found: Vec<enclosed::Enclosed>,
    document: &mut Document,
    attach: Option<Attach<'_>>,
) -> Result<()> {
    let Some(attach) = attach else {
        if !found.is_empty() {
            document.doubt(0, crate::parse::unread(found.len()));
        }
        return Ok(());
    };
    for file in found {
        attach(&file.name, &file.data)?;
    }
    Ok(())
}

fn opened(mut package: Package, marked: bool) -> Result<Document> {
    if package.holds("META-INF/container.xml") {
        return epub::read(package);
    }
    if package.holds("content.xml") {
        return odf::read(package);
    }
    let main = package.main()?;
    match main.split('/').next().unwrap_or_default() {
        "word" => docx::read(package, &main, "docx", marked),
        "ppt" => pptx::read(package, &main, "pptx"),
        "xl" => xlsx::read(package, &main),
        _ => bail!("it is damaged or not a document of the kind its name says"),
    }
}

fn older(compound: &Compound, attach: Option<Attach<'_>>, marked: bool) -> Result<Document> {
    let names = compound.names();
    let has = |name: &str| names.iter().any(|own| own.eq_ignore_ascii_case(name));
    if has("EncryptedPackage") {
        bail!("it is password-protected; supply an unlocked copy");
    }
    let mut document = if has("Workbook") || has("Book") {
        xls::read(compound)?
    } else if has("WordDocument") {
        doc::read(compound, marked)?
    } else if has("PowerPoint Document") {
        ppt::read(compound)?
    } else if has("__properties_version1.0") {
        return msg::read(compound, attach);
    } else {
        bail!("it is damaged or not a document of the kind its name says")
    };
    embedded(enclosed::pooled(compound), &mut document, attach)?;
    Ok(document)
}

fn web(path: &Path) -> Result<Document> {
    let mut text = charset::text(&std::fs::read(path)?, None);
    if text.trim_start().starts_with("<?xml") {
        text = epub::opened(&text);
    }
    let mut out = build::Builder::new();
    out.source = Some(html::write(&text, &mut out));
    Ok(out.finish("html"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_core::layout::{self, RenderOptions};
    use std::collections::HashMap;

    fn made(parts: &[(&str, &str)]) -> Package {
        let parts: HashMap<String, Vec<u8>> = parts
            .iter()
            .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()))
            .collect();
        Package::made(parts)
    }

    fn relation(id: &str, kind: &str, target: &str) -> String {
        format!(r#"<Relationship Id="{id}" Type="x/{kind}" Target="{target}"/>"#)
    }

    #[test]
    fn a_contract_keeps_its_numbers_notes_changes_and_accounting() {
        let relations = [
            relation("r1", "numbering", "numbering.xml"),
            relation("r2", "footnotes", "footnotes.xml"),
            relation("r3", "header", "header1.xml"),
        ]
        .concat();
        let package = made(&[
            (
                "word/_rels/document.xml.rels",
                &format!("<Relationships>{relations}</Relationships>"),
            ),
            ("word/header1.xml", "<hdr><p><r><t>cut short"),
            (
                "word/numbering.xml",
                r#"<numbering><abstractNum abstractNumId="0">
                <lvl ilvl="0"><start val="3"/><numFmt val="decimal"/><lvlText val="Section %1."/></lvl>
                <lvl ilvl="1"><start val="1"/><numFmt val="lowerLetter"/><lvlText val="(%2)"/></lvl>
                </abstractNum><num numId="1"><abstractNumId val="0"/></num></numbering>"#,
            ),
            (
                "word/footnotes.xml",
                r#"<footnotes><footnote id="2"><p><r><t>As amended.</t></r></p></footnote></footnotes>"#,
            ),
            (
                "word/document.xml",
                r#"<document xmlns:r="r"><body>
                <p><pPr><numPr><ilvl val="0"/><numId val="1"/></numPr></pPr><r><t>Term</t></r></p>
                <p><pPr><numPr><ilvl val="1"/><numId val="1"/></numPr></pPr><r><t>One year</t></r><r><footnoteReference id="2"/></r></p>
                <p><pPr><numPr><ilvl val="0"/><numId val="1"/></numPr></pPr><r><t>Rent</t></r></p>
                <p><r><t xml:space="preserve">Due on the </t></r><del><r><delText>first</delText></r></del><ins><r><t>fifth</t></r></ins></p>
                <tbl><tr><tc><tcPr><gridSpan val="2"/></tcPr><p><r><t>Unit</t></r></p></tc></tr>
                <tr><tc><p><r><t>1A</t></r></p></tc><tc><p><r><t>900</t></r></p></tc></tr></tbl>
                <sectPr><headerReference r:id="r3" type="default"/></sectPr></body></document>"#,
            ),
        ]);
        let document = docx::read(package, "word/document.xml", "docx", false).unwrap();
        let text = layout::markdown(&document, RenderOptions::default());
        for part in ["Section 3. Term", "(a) One year", "Section 4. Rent"] {
            assert!(text.contains(part), "{part} is not in {text}");
        }
        assert!(text.contains("Due on the fifth") && !text.contains("first"));
        assert!(text.contains("As amended.") && text.contains("colspan=\"2\""));
        let reasons = document.routing[0].reasons.join("\n");
        assert!(reasons.contains("1 insertion(s) kept, 1 deletion(s) left out"));
        assert!(reasons.contains("word/header1.xml cannot be read"));
        assert!(!reasons.contains("characters"), "{reasons}");
    }

    #[test]
    fn a_redline_shows_both_readings_and_every_comment() {
        let package = made(&[
            (
                "word/_rels/document.xml.rels",
                &format!(
                    "<Relationships>{}</Relationships>",
                    relation("r1", "comments", "comments.xml")
                ),
            ),
            (
                "word/comments.xml",
                r#"<comments><comment id="7" author="Jane Roe" date="2024-05-05T10:00:00Z"><p><r><t>Too early.</t></r></p></comment></comments>"#,
            ),
            (
                "word/document.xml",
                r#"<document><body>
                <p><r><t xml:space="preserve">Due on the </t></r><commentRangeStart id="7"/><del author="Jane Roe"><r><delText>first</delText></r></del><ins author="Jane Roe"><r><t>fifth</t></r></ins><r><t xml:space="preserve"> day</t></r><commentRangeEnd id="7"/><r><commentReference id="7"/></r></p>
                <tbl><tr><tc><p><r><t>Unit</t></r></p></tc></tr><tr><trPr><del author="Jane Roe"/></trPr><tc><p><del><r><delText>1A</delText></r></del></p></tc></tr></tbl>
                </body></document>"#,
            ),
        ]);
        let document = docx::read(package, "word/document.xml", "docx", true).unwrap();
        for options in [RenderOptions::default(), RenderOptions::plain()] {
            let text = layout::markdown(&document, options);
            for part in [
                "Due on the <del>first</del><ins>fifth</ins> day[^c1]",
                "| <del>1A</del> |",
                "[^c1]: Jane Roe, 2024-05-05 on \"fifth day\": Too early.",
            ] {
                assert!(text.contains(part), "{part} is not in {text}");
            }
        }
        assert_eq!(document.stats.chars_in, document.stats.chars_out);
        assert_eq!(document.routing[0].reasons.len(), 1);
    }

    #[test]
    fn a_bold_line_above_its_text_is_a_heading_and_a_signature_block_is_not() {
        let plain = |text: &str| format!("<p><r><t>{text}</t></r></p>");
        let bold = |text: &str| format!("<p><r><rPr><b/></rPr><t>{text}</t></r></p>");
        let body =
            "The tenant pays the rent on the first day of every month without any deduction."
                .repeat(3);
        let parts = [
            bold("Payment of Rent"),
            plain(&body),
            bold("Date: 5 May 2024"),
            plain(&body),
            bold("Step 2: Notice"),
            plain(&body),
            bold("Jane Roe"),
            bold("Managing Partner"),
            bold("Roe and Partners"),
            plain(&body),
            bold("Signature:"),
        ]
        .concat();
        let package = made(&[(
            "word/document.xml",
            &format!("<document><body>{parts}</body></document>"),
        )]);
        let document = docx::read(package, "word/document.xml", "docx", false).unwrap();
        let headings: Vec<&str> = document
            .elements
            .iter()
            .filter(|e| e.role == layout::Role::Heading)
            .map(|e| e.text.as_str())
            .collect();
        assert_eq!(headings, ["Payment of Rent", "Step 2: Notice"]);
    }

    #[test]
    fn a_sheet_shows_values_as_the_program_would_and_survives_far_cells() {
        let package = made(&[
            (
                "xl/_rels/workbook.xml.rels",
                &format!(
                    "<Relationships>{}{}</Relationships>",
                    relation("r1", "worksheet", "sheet1.xml"),
                    relation("r2", "styles", "styles.xml")
                ),
            ),
            (
                "xl/workbook.xml",
                r#"<workbook xmlns:r="r"><sheets><sheet name="Rent roll" r:id="r1"/></sheets></workbook>"#,
            ),
            (
                "xl/styles.xml",
                r##"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="&quot;$&quot;#,##0.00;(&quot;$&quot;#,##0.00)"/></numFmts>
                <cellXfs><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="164"/></cellXfs></styleSheet>"##,
            ),
            (
                "xl/sheet1.xml",
                r#"<worksheet><sheetData>
                <row r="1"><c r="A1" t="inlineStr"><is><t>Paid</t></is></c><c r="B1" t="inlineStr"><is><t>Amount</t></is></c></row>
                <row r="2"><c r="A2" s="1"><v>45292</v></c><c r="B2" s="2"><v>-1234.5</v></c></row>
                <row r="4294967295"><c r="ZZZZ4294967295"><v>7</v></c></row>
                </sheetData></worksheet>"#,
            ),
        ]);
        let document = xlsx::read(package, "xl/workbook.xml").unwrap();
        let text = layout::markdown(&document, RenderOptions::default());
        assert!(text.contains("| 1/1/2024 | ($1,234.50) |"), "{text}");
        let reasons = document.routing[0].reasons.join("\n");
        assert!(
            reasons.contains("outside the limits of a sheet"),
            "{reasons}"
        );
    }
}
