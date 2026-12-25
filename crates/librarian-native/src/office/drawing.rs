use super::{
    build::{Grid, GridCell, Rich},
    package::{Package, Reading, Relations, Xml},
};
use std::collections::HashMap;

pub fn chosen(alternate: Xml<'_>) -> Option<Xml<'_>> {
    alternate
        .part("Choice")
        .or_else(|| alternate.part("Fallback"))
}

fn points(node: Option<Xml<'_>>) -> Vec<(usize, String)> {
    let Some(node) = node else {
        return Vec::new();
    };
    node.descendants()
        .filter(|n| n.is("pt"))
        .filter_map(|point| {
            let at = point.value("idx")?.parse().ok()?;
            let text = point
                .part("v")?
                .text()
                .unwrap_or_default()
                .trim()
                .to_owned();
            Some((at, text))
        })
        .collect()
}

pub fn figure(text: &str) -> String {
    match text.parse::<f64>() {
        Ok(number) if text.len() > 12 && number.is_finite() => {
            let rounded = format!("{number:.6}");
            rounded
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        }
        _ => text.to_owned(),
    }
}

pub fn shown(node: Xml<'_>) -> String {
    let mut lines = Vec::new();
    for paragraph in node.descendants().filter(|n| n.is("p")) {
        let line: String = paragraph
            .descendants()
            .filter(|n| n.is("t"))
            .filter_map(|n| n.text())
            .collect();
        if !line.trim().is_empty() {
            lines.push(line.trim().to_owned());
        }
    }
    lines.join(" ")
}

pub struct Chart {
    pub title: String,
    pub grid: Option<Grid>,
}

pub fn chart(package: &mut Package, part: &str) -> Option<Chart> {
    let xml = package.found(part)?;
    let tree = package.tree(&xml, part)?;
    let root = tree.root_element();
    let title = root
        .descendants()
        .find(|n| n.is("chart"))
        .and_then(|n| n.part("title"))
        .map(shown)
        .unwrap_or_default();
    let mut names: Vec<String> = Vec::new();
    let mut labels: Vec<(usize, String)> = Vec::new();
    let mut columns: Vec<HashMap<usize, String>> = Vec::new();
    for series in root.descendants().filter(|n| n.is("ser")) {
        let name = series
            .part("tx")
            .map(|n| {
                points(Some(n))
                    .into_iter()
                    .map(|point| point.1)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let values = points(series.part("val").or_else(|| series.part("yVal")));
        if values.is_empty() {
            continue;
        }
        if labels.is_empty() {
            labels = points(series.part("cat").or_else(|| series.part("xVal")));
        }
        names.push(name);
        columns.push(
            values
                .into_iter()
                .map(|(at, text)| (at, figure(&text)))
                .collect(),
        );
    }
    plotted(title, &names, labels, &columns)
}

pub fn plotted(
    title: String,
    names: &[String],
    labels: Vec<(usize, String)>,
    columns: &[HashMap<usize, String>],
) -> Option<Chart> {
    let count = columns
        .iter()
        .flat_map(|column| column.keys())
        .chain(labels.iter().map(|(at, _)| at))
        .max()
        .map_or(0, |at| at + 1);
    if columns.is_empty() || count == 0 || count > 5000 {
        return (!title.is_empty()).then_some(Chart { title, grid: None });
    }
    let labels: HashMap<usize, String> = labels.into_iter().collect();
    let mut cells = Vec::new();
    let mut put = |row: usize, col: usize, text: &str| {
        cells.push(GridCell {
            row: row as u32,
            col: col as u32,
            rowspan: 1,
            colspan: 1,
            header: row == 0,
            content: Rich::made(text),
        });
    };
    put(0, 0, "");
    for (at, name) in names.iter().enumerate() {
        put(0, at + 1, name);
    }
    for row in 0..count {
        put(row + 1, 0, labels.get(&row).map_or("", String::as_str));
        for (at, column) in columns.iter().enumerate() {
            put(row + 1, at + 1, column.get(&row).map_or("", String::as_str));
        }
    }
    Some(Chart {
        title,
        grid: Some(Grid {
            rows: count as u32 + 1,
            cols: names.len() as u32 + 1,
            cells,
        }),
    })
}

pub fn diagram(package: &mut Package, part: &str) -> Vec<(u8, Rich)> {
    let Some(xml) = package.found(part) else {
        return Vec::new();
    };
    let Some(tree) = package.tree(&xml, part) else {
        return Vec::new();
    };
    let root = tree.root_element();
    let mut texts: HashMap<&str, String> = HashMap::new();
    let mut top = Vec::new();
    for point in root
        .descendants()
        .filter(|n| n.is("pt") && n.value("modelId").is_some())
    {
        let id = point.value("modelId").unwrap_or_default();
        match point.value("type") {
            None | Some("node" | "asst") => {
                texts.insert(id, point.part("t").map(shown).unwrap_or_default());
            }
            Some("doc") => top.push(id),
            _ => {}
        }
    }
    let mut below: HashMap<&str, Vec<(u32, &str)>> = HashMap::new();
    for link in root
        .descendants()
        .filter(|n| n.is("cxn") && matches!(n.value("type"), None | Some("parOf")))
    {
        if let (Some(from), Some(to)) = (link.value("srcId"), link.value("destId")) {
            let order = link
                .value("srcOrd")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            below.entry(from).or_default().push((order, to));
        }
    }
    for children in below.values_mut() {
        children.sort_unstable();
    }
    let mut out = Vec::new();
    let mut waiting: Vec<(u8, &str)> = top.into_iter().rev().map(|id| (0, id)).collect();
    let mut seen = std::collections::HashSet::new();
    while let Some((depth, id)) = waiting.pop() {
        if !seen.insert(id) {
            continue;
        }
        let text = texts.get(id).filter(|text| !text.is_empty());
        if let Some(text) = text {
            out.push((depth.saturating_sub(1), Rich::made(text.as_str())));
        }
        for (_, child) in below.get(id).into_iter().flatten().rev() {
            waiting.push((depth.saturating_add(1), child));
        }
    }
    out
}

pub fn target(relations: &Relations, id: Option<&str>) -> Option<String> {
    let relation = relations.get(id?)?;
    (!relation.external).then(|| relation.target.clone())
}

pub fn link(relations: &Relations, id: Option<&str>) -> Option<String> {
    let relation = relations.get(id?)?;
    (relation.external && address(&relation.target)).then(|| cleaned(&relation.target))
}

pub fn address(target: &str) -> bool {
    ["https://", "http://", "mailto:", "ftp://", "tel:"]
        .iter()
        .any(|scheme| {
            target
                .get(..scheme.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
        })
}

pub fn cleaned(target: &str) -> String {
    target
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .flat_map(|c| match c {
            ' ' => "%20".chars().collect::<Vec<_>>(),
            '(' => "%28".chars().collect(),
            ')' => "%29".chars().collect(),
            '<' => "%3C".chars().collect(),
            '>' => "%3E".chars().collect(),
            c => vec![c],
        })
        .collect()
}
