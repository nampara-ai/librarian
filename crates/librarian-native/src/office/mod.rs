mod build;
mod charset;
mod compound;
mod delimited;
mod doc;
mod docx;
mod draft;
mod drawing;
mod epub;
mod escher;
mod flat;
mod format;
mod html;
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
mod xls;
mod xlsb;
mod xlsx;

use anyhow::{Result, bail};
use compound::Compound;
use librarian_core::layout::Document;
use package::Package;
use std::{io::Read, path::Path};

pub const FORMATS: &[&str] = &[
    "docx", "docm", "dotx", "dotm", "pptx", "pptm", "ppsx", "ppsm", "potx", "potm", "xlsx", "xlsm",
    "xltx", "xltm", "xlsb", "doc", "dot", "rtf", "ppt", "pps", "pot", "xls", "xlt", "html", "htm",
    "xhtml", "epub", "eml", "msg", "odt", "ott", "odm", "ods", "ots", "odp", "otp", "odg", "otg",
    "fodt", "fods", "fodp", "fodg", "csv", "tsv", "txt",
];

pub fn supported(extension: &str) -> bool {
    FORMATS.contains(&extension)
}

pub fn parse(path: &Path) -> Result<Document> {
    let mut head = Vec::new();
    std::fs::File::open(path)?
        .take(4096)
        .read_to_end(&mut head)?;
    if compound::is(&head) {
        return older(&Compound::new(std::fs::read(path)?)?);
    }
    if head.starts_with(b"PK") {
        return packaged(path);
    }
    if rtf::is(&head) {
        return rtf::read(&std::fs::read(path)?);
    }
    if odf::is(&head) {
        return odf::flat(&charset::text(&std::fs::read(path)?, None));
    }
    if let Some(package) = flat::package(path, &head)? {
        return opened(package);
    }
    if matches!(head.as_slice(), [9, 0 | 2 | 4, ..]) {
        bail!("it was written by an Excel version older than 5.0; save it as .xlsx");
    }
    match crate::extract::format(path).as_str() {
        "html" | "htm" | "xhtml" => web(path),
        "eml" => mail::read(path),
        "csv" => delimited::read(&std::fs::read(path)?, b',', "csv"),
        "tsv" => delimited::read(&std::fs::read(path)?, b'\t', "tsv"),
        "txt" => Ok(delimited::text(&std::fs::read(path)?)),
        "doc" | "xls" | "xlt" | "ppt" if html::is(&head) => web(path),
        _ => bail!("it is damaged or not a document of the kind its name says"),
    }
}

fn packaged(path: &Path) -> Result<Document> {
    opened(Package::open(path)?)
}

fn opened(mut package: Package) -> Result<Document> {
    if package.holds("META-INF/container.xml") {
        return epub::read(package);
    }
    if package.holds("content.xml") {
        return odf::read(package);
    }
    let main = package.main()?;
    match main.split('/').next().unwrap_or_default() {
        "word" => docx::read(package, &main, "docx"),
        "ppt" => pptx::read(package, &main, "pptx"),
        "xl" => xlsx::read(package, &main),
        _ => bail!("it is damaged or not a document of the kind its name says"),
    }
}

fn older(compound: &Compound) -> Result<Document> {
    let names = compound.names();
    let has = |name: &str| names.iter().any(|own| own.eq_ignore_ascii_case(name));
    if has("EncryptedPackage") {
        bail!("it is password-protected; supply an unlocked copy");
    }
    if has("Workbook") || has("Book") {
        return xls::read(compound);
    }
    if has("WordDocument") {
        return doc::read(compound);
    }
    if has("PowerPoint Document") {
        return ppt::read(compound);
    }
    if has("__properties_version1.0") {
        return msg::read(compound);
    }
    bail!("it is damaged or not a document of the kind its name says")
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
