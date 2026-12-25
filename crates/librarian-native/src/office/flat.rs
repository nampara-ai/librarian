use super::{
    charset,
    package::{Package, Reading, Xml, parsed},
};
use anyhow::Result;
use base64::Engine;
use std::{collections::HashMap, path::Path};

pub fn package(path: &Path, head: &[u8]) -> Result<Option<Package>> {
    let start = charset::text(head, None);
    let packed = start.contains("http://schemas.microsoft.com/office/2006/xmlPackage");
    let older = start.contains("http://schemas.microsoft.com/office/word/2003/wordml");
    if !packed && !older {
        return Ok(None);
    }
    let xml = charset::text(&std::fs::read(path)?, None);
    let tree = parsed(&xml, "the file")?;
    let root = tree.root_element();
    Ok(Some(if packed {
        parts(root, &xml)
    } else {
        word(root, &xml)
    }))
}

fn copied(node: Xml<'_>, xml: &str) -> String {
    let mut text = xml[node.range()].to_owned();
    let mut names = String::new();
    for space in node.namespaces() {
        let (name, uri) = (space.name(), space.uri());
        let mark = name.map_or_else(|| "xmlns=".to_owned(), |name| format!("xmlns:{name}="));
        let end = text.find('>').unwrap_or(text.len());
        if name != Some("xml") && !text[..end].contains(&mark) {
            names.push_str(&format!(" {mark}\"{uri}\""));
        }
    }
    let at = text.find([' ', '>', '/', '\n']).unwrap_or(text.len());
    text.insert_str(at, &names);
    text
}

fn parts(root: Xml<'_>, xml: &str) -> Package {
    let mut found = HashMap::new();
    for part in root.parts().filter(|n| n.is("part")) {
        let Some(name) = part.value("name") else {
            continue;
        };
        let data = if let Some(inner) = part.part("xmlData").and_then(|n| n.parts().next()) {
            copied(inner, xml).into_bytes()
        } else if let Some(text) = part.part("binaryData").and_then(|n| n.text()) {
            let clean: String = text.split_whitespace().collect();
            base64::engine::general_purpose::STANDARD
                .decode(clean)
                .unwrap_or_default()
        } else {
            continue;
        };
        found.insert(name.trim_start_matches('/').to_owned(), data);
    }
    Package::made(found)
}

fn word(root: Xml<'_>, xml: &str) -> Package {
    let mut found = HashMap::new();
    let mut relations = String::new();
    for (name, part) in [("styles", "styles"), ("numbering", "lists")] {
        let Some(node) = root.part(part) else {
            continue;
        };
        let mut text = copied(node, xml);
        if part == "lists" {
            for (from, to) in [
                ("listDefId=", "abstractNumId="),
                ("listDef", "abstractNum"),
                ("w:ilfo=", "w:numId="),
                (":ilst ", ":abstractNumId "),
                (":list ", ":num "),
                (":list>", ":num>"),
                (":nfc w:val=\"0\"", ":numFmt w:val=\"decimal\""),
                (":nfc w:val=\"1\"", ":numFmt w:val=\"upperRoman\""),
                (":nfc w:val=\"2\"", ":numFmt w:val=\"lowerRoman\""),
                (":nfc w:val=\"3\"", ":numFmt w:val=\"upperLetter\""),
                (":nfc w:val=\"4\"", ":numFmt w:val=\"lowerLetter\""),
                (":nfc w:val=\"5\"", ":numFmt w:val=\"ordinal\""),
                (":nfc w:val=\"22\"", ":numFmt w:val=\"decimalZero\""),
                (":nfc w:val=\"23\"", ":numFmt w:val=\"bullet\""),
                (":nfc w:val=\"255\"", ":numFmt w:val=\"none\""),
            ] {
                text = text.replace(from, to);
            }
        }
        found.insert(format!("word/{name}.xml"), text.into_bytes());
        relations.push_str(&format!(
            "<Relationship Id=\"{name}\" Type=\"/{name}\" Target=\"{name}.xml\"/>"
        ));
    }
    if let Some(body) = root.part("body") {
        let text = copied(body, xml)
            .replace(":listPr>", ":numPr>")
            .replace(":listPr ", ":numPr ")
            .replace(":ilfo ", ":numId ");
        found.insert(
            "word/document.xml".to_owned(),
            format!("<document>{text}</document>").into_bytes(),
        );
    }
    found.insert(
        "word/_rels/document.xml.rels".to_owned(),
        format!("<Relationships>{relations}</Relationships>").into_bytes(),
    );
    Package::made(found)
}
