use super::{
    build::{Builder, Rich},
    charset, html,
    package::{Package, Reading, joined, parsed},
};
use anyhow::{Context, Result};
use librarian_core::layout::{Document, Role};
use std::collections::HashMap;

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

pub fn opened(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..=end];
        let name = tag[1..]
            .split(|c: char| c.is_whitespace() || matches!(c, '/' | '>'))
            .next()
            .unwrap_or_default();
        let bare = name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase();
        if tag.ends_with("/>") && !bare.is_empty() && !VOID.contains(&bare.as_str()) {
            out.push_str(&tag[..tag.len() - 2]);
            out.push_str(&format!("></{name}>"));
        } else {
            out.push_str(tag);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

pub fn unquoted(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| path.get(at + 1..at + 3))
            .flatten()
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        match code {
            Some(code) => {
                out.push(code);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn read(mut package: Package) -> Result<Document> {
    let container = package
        .text("META-INF/container.xml")?
        .context("The file holds no e-book")?;
    let main = parsed(&container, "container.xml")?
        .descendants()
        .find(|n| n.is("rootfile"))
        .and_then(|n| n.value("full-path"))
        .context("The e-book names no content")?
        .to_owned();
    let folder = main.rsplit_once('/').map_or("", |(folder, _)| folder);
    let xml = package
        .text(&main)?
        .context("The content list of the e-book is missing")?;
    let tree = parsed(&xml, &main)?;
    let root = tree.root_element();
    let items: HashMap<&str, (&str, &str)> = root
        .part("manifest")
        .into_iter()
        .flat_map(|n| n.children())
        .filter_map(|n| {
            Some((
                n.value("id")?,
                (n.value("href")?, n.value("properties").unwrap_or_default()),
            ))
        })
        .collect();
    let spine: Vec<String> = root
        .part("spine")
        .into_iter()
        .flat_map(|n| n.children())
        .filter_map(|n| items.get(n.value("idref")?))
        .filter(|(_, properties)| !properties.split_whitespace().any(|p| p == "nav"))
        .map(|(href, _)| joined(folder, &unquoted(href)))
        .collect();
    let mut out = Builder::new();
    let title = root
        .part("metadata")
        .and_then(|n| n.part("title"))
        .and_then(|n| n.text())
        .unwrap_or_default();
    out.add(Role::Title, Rich::made(title.trim()));
    let mut source = 0;
    for (at, part) in spine.iter().enumerate() {
        out.page = at as u32 + 1;
        let folder = part.rsplit_once('/').map_or("", |(folder, _)| folder);
        out.folder = Some(folder.to_owned());
        let data = package.bytes(part);
        let Some(data) = package.attempt(part, data) else {
            package.report(&mut out);
            continue;
        };
        match data {
            Some(data) => source += html::write(&opened(&charset::text(&data, None)), &mut out),
            None => out.finding(format!("the part {part} is missing from the file")),
        }
    }
    out.source = Some(source);
    Ok(out.finish("epub"))
}
