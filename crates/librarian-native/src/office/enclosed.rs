use super::{
    charset,
    compound::{Compound, half, is, word},
    package::Package,
    ppt,
};
use std::collections::HashSet;

const PLACE: &str = "/embeddings/";
const GRAPH: &[u8] = b"MSGraph.Chart";
const APART: [&str; 3] = ["Equation Native", "\u{3}OCXNAME", "\u{3}LinkInfo"];
const DOCUMENTS: [(&str, &str); 5] = [
    ("WordDocument", "doc"),
    ("Workbook", "xls"),
    ("Book", "xls"),
    ("PowerPoint Document", "ppt"),
    ("__properties_version1.0", "msg"),
];

pub struct Enclosed {
    pub name: String,
    pub data: Vec<u8>,
}

pub fn within(package: &mut Package) -> Vec<Enclosed> {
    let parts = package.parts(PLACE);
    if parts.is_empty() {
        return Vec::new();
    }
    let plotted: HashSet<String> = package
        .parts("charts/_rels/")
        .into_iter()
        .filter_map(|name| {
            let (folder, file) = name.rsplit_once("_rels/")?;
            let file = file.get(..file.len().checked_sub(5)?)?;
            package.relations(&format!("{folder}{file}")).ok()
        })
        .flat_map(|relations| relations.into_values())
        .map(|relation| relation.target.to_lowercase())
        .collect();
    parts
        .into_iter()
        .filter(|part| !plotted.contains(&part.to_lowercase()))
        .filter_map(|part| {
            let data = package.bytes(&part).ok().flatten()?;
            let name = part.rsplit('/').next().unwrap_or_default().to_owned();
            if is(&data) {
                object(name, data)
            } else {
                Some(Enclosed { name, data })
            }
        })
        .collect()
}

pub fn pooled(compound: &Compound) -> Vec<Enclosed> {
    let mut storages: Vec<(String, usize)> = Vec::new();
    for (name, storage) in compound.storages(0) {
        if name == "ObjectPool" {
            storages.extend(compound.storages(storage));
        } else if name.starts_with("MBD") {
            storages.push((name, storage));
        }
    }
    let stem = |at: usize| format!("object{}", at + 1);
    let pooled = storages.into_iter().enumerate();
    let pooled = pooled.filter_map(|(at, (_, storage))| held(compound, storage, &stem(at)));
    let shown = ppt::embedded(compound).into_iter().enumerate();
    let shown = shown.filter_map(|(at, data)| object(stem(at) + ".bin", data));
    pooled.chain(shown).collect()
}

fn object(name: String, data: Vec<u8>) -> Option<Enclosed> {
    let stem = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(stem, _)| stem);
    held(&Compound::new(data).ok()?, 0, stem)
}

pub fn held(compound: &Compound, storage: usize, stem: &str) -> Option<Enclosed> {
    let streams = compound.streams(storage);
    let has = |name: &str| streams.iter().any(|own| own.eq_ignore_ascii_case(name));
    let made = compound.stream(storage, "\u{1}CompObj").unwrap_or_default();
    let graph = made.windows(GRAPH.len()).any(|own| own == GRAPH);
    if graph || APART.iter().any(|name| has(name)) {
        return None;
    }
    let named = |ending: &str, data: Vec<u8>| {
        let name = format!("{stem}.{ending}");
        Some(Enclosed { name, data })
    };
    if streams.is_empty() {
        return None;
    }
    let native = compound.stream(storage, "\u{1}Ole10Native");
    if let Some(file) = native.and_then(wrapped) {
        return Some(file);
    }
    if let Some(data) = compound.stream(storage, "Package") {
        let ending = Package::over(data.clone()).map_or("bin", |mut inner| inner.ending());
        return named(ending, data);
    }
    if let Some(data) = compound.stream(storage, "CONTENTS")
        && data.starts_with(b"%PDF")
    {
        return named("pdf", data);
    }
    let known = DOCUMENTS.iter().find(|(stream, _)| has(stream));
    let ending = known.map_or("bin", |(_, ending)| ending);
    named(ending, compound.extracted(storage))
}

fn wrapped(data: Vec<u8>) -> Option<Enclosed> {
    let text = |at: &mut usize| {
        let rest = data.get(*at..)?;
        let end = rest.iter().position(|byte| *byte == 0)?;
        *at += end + 1;
        Some(charset::text(&rest[..end], None))
    };
    if half(&data, 4)? != 2 {
        return None;
    }
    let mut at = 6;
    let label = text(&mut at)?;
    let path = text(&mut at)?;
    at += 8;
    text(&mut at)?;
    let size = word(&data, at)? as usize;
    let data = data.get(at + 4..(at + 4).checked_add(size)?)?.to_vec();
    let name = if label.is_empty() { path } else { label };
    Some(Enclosed { name, data })
}
