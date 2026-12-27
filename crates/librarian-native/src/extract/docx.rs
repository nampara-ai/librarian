use super::*;
use roxmltree::Node;

fn xml_entry(archive: &mut zip::ZipArchive<File>, name: &str) -> Result<Option<String>> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("Cannot open DOCX part {name}")),
    };
    if file.size() > 64 * 1024 * 1024 {
        bail!("DOCX XML part exceeds 64 MiB: {name}");
    }
    let mut text = String::new();
    file.take(64 * 1024 * 1024 + 1)
        .read_to_string(&mut text)
        .with_context(|| format!("Cannot read DOCX part {name}"))?;
    if text.len() > 64 * 1024 * 1024 {
        bail!("DOCX XML part exceeds 64 MiB: {name}");
    }
    Ok(Some(text))
}
fn attr<'a>(node: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value())
}
fn note_label(node: Node<'_, '_>) -> Option<String> {
    let prefix = match node.tag_name().name() {
        "footnote" | "footnoteReference" => "fn",
        "endnote" | "endnoteReference" => "en",
        _ => return None,
    };
    let number = attr(node, "id")?.trim().parse::<i64>().ok()?;
    Some(format!("{prefix}-{number}"))
}

fn marker(node: Node<'_, '_>) -> String {
    note_label(node).map_or_else(|| "[unresolved Word note]".into(), |id| format!("[^{id}]"))
}

// Paragraph properties contain tab stops. Field results can span paragraphs
// and contain nested fields, so exclude only explicit metadata and old text.
fn visible_in_sdt(node: Node<'_, '_>) -> bool {
    !node.ancestors().any(|n| {
        let name = n.tag_name().name();
        matches!(name, "pPr" | "rPr" | "tabs" | "sectPr")
            || matches!(name, "sdtPr" | "sdtEndPr")
            || matches!(name, "tblPr" | "tblPrEx" | "trPr" | "tcPr")
            || matches!(name, "del" | "delText" | "moveFrom")
            || matches!(name, "instrText" | "delInstrText" | "fldChar" | "fldData")
    })
}

fn text(node: Node<'_, '_>) -> String {
    let mut s = String::new();
    let sdt = node.tag_name().name() == "sdt";
    let mut paragraph = None;
    for n in node.descendants().filter(|n| n.is_element()) {
        let note;
        let part = match n.tag_name().name() {
            "t" => n.text().unwrap_or(""),
            "footnoteReference" | "endnoteReference" => {
                note = marker(n);
                note.as_str()
            }
            "tab" => "\t",
            "br" | "cr" => "\n",
            "noBreakHyphen" => "‑",
            _ => continue,
        };
        if sdt {
            if part.is_empty() || !visible_in_sdt(n) {
                continue;
            }
            let current = n.ancestors().find(|a| a.tag_name().name() == "p");
            if current != paragraph && !s.is_empty() {
                s.push_str("\n\n");
            }
            paragraph = current;
        }
        s.push_str(part);
    }
    s
}

fn math(node: Node<'_, '_>) -> String {
    let child = |name: &str| {
        node.children()
            .find(|n| n.is_element() && n.tag_name().name() == name)
            .map(math)
            .unwrap_or_default()
    };
    match node.tag_name().name() {
        "t" => node
            .text()
            .unwrap_or("")
            .replace('\\', "\\backslash ")
            .replace('{', "\\{")
            .replace('}', "\\}"),
        "f" => format!("\\frac{{{}}}{{{}}}", child("num"), child("den")),
        "sSup" => format!("{{{}}}^{{{}}}", child("e"), child("sup")),
        "sSub" => format!("{{{}}}_{{{}}}", child("e"), child("sub")),
        "sSubSup" => format!(
            "{{{}}}_{{{}}}^{{{}}}",
            child("e"),
            child("sub"),
            child("sup")
        ),
        "rad" => {
            let d = child("deg");
            if d.is_empty() {
                format!("\\sqrt{{{}}}", child("e"))
            } else {
                format!("\\sqrt[{d}]{{{}}}", child("e"))
            }
        }
        "rPr" | "ctrlPr" | "oMathParaPr" | "fPr" | "radPr" | "sSupPr" | "sSubPr" => String::new(),
        _ => node
            .children()
            .filter(|n| n.is_element())
            .map(math)
            .collect(),
    }
}

fn escaped(value: &str) -> String {
    value
        .chars()
        .flat_map(|c| {
            if "\\`*_{}[]<>#!|$~".contains(c) {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect()
}

fn inline(node: Node<'_, '_>, rels: &BTreeMap<String, String>) -> String {
    let children = || {
        node.children()
            .filter(|n| n.is_element())
            .map(|n| inline(n, rels))
            .collect::<String>()
    };
    match node.tag_name().name() {
        "t" => escaped(node.text().unwrap_or("")),
        "tab" => "    ".into(),
        "br" | "cr" => "  \n".into(),
        "noBreakHyphen" => "‑".into(),
        "softHyphen" => "\u{ad}".into(),
        "oMath" => format!("${}$", math(node)),
        "oMathPara" => format!("\n\n$$\n{}\n$$\n\n", math(node)),
        "footnoteReference" | "endnoteReference" => marker(node),
        "rPr" | "pPr" | "drawing" | "pict" | "instrText" | "del" => String::new(),
        "r" => {
            let mut content = children();
            let properties = node.children().find(|n| n.tag_name().name() == "rPr");
            let enabled = |name: &str| {
                properties.is_some_and(|p| {
                    p.children().any(|n| {
                        n.tag_name().name() == name
                            && !matches!(attr(n, "val"), Some("0" | "false" | "off"))
                    })
                })
            };
            if !content.trim().is_empty() {
                let leading = content.len() - content.trim_start().len();
                let trailing = content.trim_end().len();
                let mut body = content[leading..trailing].to_owned();
                if enabled("i") {
                    body = format!("*{body}*");
                }
                if enabled("b") {
                    body = format!("**{body}**");
                }
                if enabled("strike") {
                    body = format!("~~{body}~~");
                }
                content = format!("{}{body}{}", &content[..leading], &content[trailing..]);
            }
            content
        }
        "hyperlink" => {
            let content = children();
            let target = attr(node, "id")
                .and_then(|id| rels.get(id))
                .cloned()
                .or_else(|| attr(node, "anchor").map(|s| format!("#{s}")));
            if let Some(target) = target.filter(|s| {
                s.starts_with("https://")
                    || s.starts_with("http://")
                    || s.starts_with("mailto:")
                    || s.starts_with('#')
            }) {
                format!(
                    "[{content}](<{}>)",
                    target
                        .replace('<', "%3C")
                        .replace('>', "%3E")
                        .replace(['\r', '\n'], "")
                )
            } else {
                content
            }
        }
        _ => children(),
    }
}

fn numbering(xml: &str) -> Result<BTreeMap<(String, u32), (bool, u32)>> {
    let document = roxmltree::Document::parse(xml)?;
    let mut result = BTreeMap::new();
    for number in document
        .descendants()
        .filter(|n| n.tag_name().name() == "num")
    {
        let Some(id) = attr(number, "numId") else {
            continue;
        };
        let abstract_id = number
            .children()
            .find(|n| n.tag_name().name() == "abstractNumId")
            .and_then(|n| attr(n, "val"));
        let definition = document.descendants().find(|n| {
            n.tag_name().name() == "abstractNum" && attr(*n, "abstractNumId") == abstract_id
        });
        for level in definition
            .into_iter()
            .flat_map(|n| n.children())
            .filter(|n| n.tag_name().name() == "lvl")
        {
            let depth = attr(level, "ilvl")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let ordered = level
                .children()
                .find(|n| n.tag_name().name() == "numFmt")
                .and_then(|n| attr(n, "val"))
                != Some("bullet");
            let start = level
                .children()
                .find(|n| n.tag_name().name() == "start")
                .and_then(|n| attr(n, "val"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(1);
            let override_start = number
                .children()
                .find(|n| {
                    n.tag_name().name() == "lvlOverride"
                        && attr(*n, "ilvl").and_then(|s| s.parse().ok()) == Some(depth)
                })
                .and_then(|n| {
                    n.children()
                        .find(|n| n.tag_name().name() == "startOverride")
                })
                .and_then(|n| attr(n, "val"))
                .and_then(|s| s.parse().ok());
            result.insert(
                (id.to_owned(), depth),
                (ordered, override_start.unwrap_or(start)),
            );
        }
    }
    Ok(result)
}

pub(super) fn extract(
    library: &Library,
    job: i64,
    document: &str,
    path: &Path,
    config: &Config,
) -> Result<()> {
    let mut archive = zip::ZipArchive::new(File::open(path)?).context("Invalid DOCX archive")?;
    let xml =
        xml_entry(&mut archive, "word/document.xml")?.context("DOCX has no word/document.xml")?;
    let rels_xml = xml_entry(&mut archive, "word/_rels/document.xml.rels")?
        .unwrap_or_else(|| "<Relationships/>".into());
    let rels_doc = roxmltree::Document::parse(&rels_xml)?;
    let rels: BTreeMap<String, String> = rels_doc
        .descendants()
        .filter(|n| n.has_tag_name("Relationship"))
        .filter_map(|n| Some((n.attribute("Id")?.into(), n.attribute("Target")?.into())))
        .collect();
    let doc = roxmltree::Document::parse(&xml).context("Invalid DOCX document XML")?;
    let body = doc
        .descendants()
        .find(|n| n.tag_name().name() == "body")
        .context("DOCX body missing")?;
    let mut ordinal = 0u64;
    let numbering = numbering(
        &xml_entry(&mut archive, "word/numbering.xml")?.unwrap_or_else(|| "<numbering/>".into()),
    )?;
    let mut notes = Vec::new();
    let mut counts = BTreeMap::<String, usize>::new();
    for (entry, kind) in [
        ("word/footnotes.xml", "footnote"),
        ("word/endnotes.xml", "endnote"),
    ] {
        let Some(xml) = xml_entry(&mut archive, entry)? else {
            continue;
        };
        let doc = roxmltree::Document::parse(&xml)
            .with_context(|| format!("Invalid DOCX part {entry}"))?;
        for note in doc
            .root_element()
            .children()
            .filter(|n| n.tag_name().name() == kind)
        {
            if matches!(
                attr(note, "type"),
                Some("separator" | "continuationSeparator" | "continuationNotice")
            ) || note
                .descendants()
                .any(|n| matches!(n.tag_name().name(), "separator" | "continuationSeparator"))
            {
                continue;
            }
            let id = note_label(note)
                .with_context(|| format!("Invalid {kind} identifier in {entry}"))?;
            *counts.entry(id.clone()).or_default() += 1;
            notes.push((id, text(note)));
        }
    }
    let mut list_counts: BTreeMap<(String, u32), u32> = BTreeMap::new();
    for node in body.children().filter(|n| n.is_element()) {
        if !library.active(job)? {
            bail!("Job paused or cancelled");
        }
        let id = format!("docx-{ordinal}");
        let raw = text(node);
        let mut blocks = Vec::new();
        let mut visuals = Vec::new();
        let mut findings = Vec::new();
        let references: std::collections::BTreeSet<_> = node
            .descendants()
            .filter(|n| {
                matches!(
                    n.tag_name().name(),
                    "footnoteReference" | "endnoteReference"
                ) && (node.tag_name().name() != "sdt" || visible_in_sdt(*n))
            })
            .map(note_label)
            .collect();
        for label in references {
            let Some(label) = label else {
                findings.push("DOCX note reference has no valid identifier.".into());
                continue;
            };
            match counts.get(&label) {
                Some(1) => {}
                None => findings.push(format!(
                    "DOCX note {label} has no definition in the source."
                )),
                Some(n) => findings.push(format!(
                    "DOCX note {label} has {n} definitions. Compare the source before choosing one."
                )),
            }
        }
        let mut grid = None;
        match node.tag_name().name() {
            "p" => {
                let style = node
                    .descendants()
                    .find(|n| n.tag_name().name() == "pStyle")
                    .and_then(|n| attr(n, "val"))
                    .unwrap_or("");
                let mut markdown = inline(node, &rels);
                if !markdown.trim().is_empty() {
                    if let Some(level) = style
                        .strip_prefix("Heading")
                        .or_else(|| style.strip_prefix("heading"))
                        .and_then(|s| s.parse::<u8>().ok())
                        .filter(|n| (1..=6).contains(n))
                    {
                        markdown =
                            format!("{} {}", "#".repeat(usize::from(level)), markdown.trim());
                    } else if let Some(num) = node
                        .descendants()
                        .find(|n| n.tag_name().name() == "numId")
                        .and_then(|n| attr(n, "val"))
                    {
                        let level = node
                            .descendants()
                            .find(|n| n.tag_name().name() == "ilvl")
                            .and_then(|n| attr(n, "val"))
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0u32);
                        let key = (num.to_owned(), level);
                        let (ordered, start) = numbering.get(&key).copied().unwrap_or((true, 1));
                        list_counts.retain(|(list, depth), _| list != num || *depth <= level);
                        let number = list_counts.entry(key).or_insert(start.saturating_sub(1));
                        *number += 1;
                        let indent = "    ".repeat(level.min(8) as usize);
                        let marker = if ordered {
                            format!("{number}.")
                        } else {
                            "-".into()
                        };
                        markdown = format!(
                            "{indent}{marker} {}",
                            markdown.trim().replace('\n', &format!("\n{indent}    "))
                        );
                    }
                    blocks.push(segment(
                        &id,
                        0,
                        0,
                        raw.len(),
                        Content::MarkdownProse { text: markdown },
                    ));
                }
                for blip in node.descendants().filter(|n| n.tag_name().name() == "blip") {
                    if let Some(target) = attr(blip, "embed").and_then(|key| rels.get(key)) {
                        let entry = if target.starts_with('/') {
                            target.trim_start_matches('/').to_owned()
                        } else {
                            format!("word/{target}")
                        };
                        let file = archive
                            .by_name(&entry)
                            .with_context(|| format!("Missing DOCX media {entry}"))?;
                        if file.size() > 64 * 1024 * 1024 {
                            bail!("DOCX media exceeds size limit");
                        }
                        let mut bytes = Vec::new();
                        file.take(64 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
                        if bytes.len() > 64 * 1024 * 1024 {
                            bail!("DOCX media exceeds size limit");
                        }
                        match image::load_from_memory(&bytes) {
                            Ok(image) => {
                                let asset = save_image(library, &image)?;
                                visuals.push(Visual {
                                    asset,
                                    purpose: "figure".into(),
                                    replace_page: false,
                                    after_block: blocks.len(),
                                });
                            }
                            Err(_) => {
                                let extension = Path::new(target)
                                    .extension()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("bin");
                                save_asset(library, &bytes, extension)?;
                                findings.push(format!("Unsupported embedded image format: {extension}; original media retained"));
                            }
                        }
                    }
                }
            }
            "tbl" => {
                let mut cells: Vec<Cell> = Vec::new();
                let mut rows = 0;
                let mut columns = 0;
                let mut previous = BTreeMap::<(u32, u32), usize>::new();
                for row in node.children().filter(|n| n.tag_name().name() == "tr") {
                    let mut current = BTreeMap::new();
                    let header = row
                        .descendants()
                        .any(|n| n.tag_name().name() == "tblHeader");
                    let mut col = 0u32;
                    for cell in row.children().filter(|n| n.tag_name().name() == "tc") {
                        let properties = cell.children().find(|n| n.tag_name().name() == "tcPr");
                        let property = |name: &str| {
                            properties
                                .and_then(|p| p.children().find(|n| n.tag_name().name() == name))
                                .or_else(|| cell.children().find(|n| n.tag_name().name() == name))
                        };
                        let span = property("gridSpan")
                            .and_then(|n| attr(n, "val"))
                            .map(|value| value.trim().parse::<u32>())
                            .transpose()
                            .context(
                                "DOCX table exceeds the cell limit or has an invalid column span",
                            )?
                            .unwrap_or(1)
                            .max(1);
                        let end = col
                            .checked_add(span)
                            .context("DOCX table exceeds the cell limit")?;
                        columns = columns.max(end);
                        check_table_size("DOCX", rows + 1, columns)?;
                        let merge = property("vMerge");
                        let continuing = merge.is_some_and(|v| attr(v, "val") != Some("restart"));
                        let position = (col, span);
                        let value = text(cell);
                        let index = if continuing
                            && value.trim().is_empty()
                            && let Some(&prior) = previous.get(&position)
                        {
                            cells[prior].row_span += 1;
                            prior
                        } else {
                            if continuing {
                                let reason = if value.trim().is_empty() {
                                    "no matching cell above"
                                } else {
                                    "continuation contains text"
                                };
                                findings.push(format!("DOCX vertical merge at row {}, column {} kept as a separate cell ({reason}).",rows+1,col+1));
                            }
                            cells.push(Cell {
                                row: rows,
                                column: col,
                                row_span: 1,
                                column_span: span,
                                header: header && !continuing,
                                text: value,
                            });
                            cells.len() - 1
                        };
                        if merge.is_some() {
                            current.insert(position, index);
                        }
                        col = end;
                    }
                    previous = current;
                    rows += 1;
                }
                check_table_size("DOCX", rows, columns)?;
                let occupied: std::collections::BTreeSet<_> = cells
                    .iter()
                    .flat_map(|c| {
                        (c.row..c.row + c.row_span).flat_map(move |r| {
                            (c.column..c.column + c.column_span).map(move |col| (r, col))
                        })
                    })
                    .collect();
                let mut original = OriginalGrid::default();
                for r in 0..rows {
                    for col in 0..columns {
                        if !occupied.contains(&(r, col)) {
                            original.padding.push(r * columns + col);
                            cells.push(Cell {
                                row: r,
                                column: col,
                                row_span: 1,
                                column_span: 1,
                                header: false,
                                text: String::new(),
                            });
                        }
                    }
                }
                grid = Some(original);
                blocks.push(segment(
                    &id,
                    0,
                    0,
                    raw.len(),
                    Content::Table {
                        rows,
                        columns,
                        cells,
                        caption: String::new(),
                    },
                ));
            }
            "sectPr" => continue,
            other => {
                if !raw.trim().is_empty() {
                    blocks.extend(plain_blocks(&raw, &id, 0, config.processing.chunk_bytes));
                    findings.push(format!("DOCX structure {other} retained as text"));
                } else {
                    continue;
                }
            }
        }
        persist_with_grid(
            library,
            job,
            document,
            ordinal,
            &Observation {
                page: 0,
                method: "docx-xml".into(),
                raw_text: raw,
                blocks,
                visuals,
                findings,
            },
            grid,
        )?;
        ordinal += 1;
    }
    for (id, raw) in notes {
        let md = format!("[^{id}]: {}", raw.replace('\n', "\n    "));
        let key = if counts[&id] > 1 {
            format!("{id}-part-{ordinal}")
        } else {
            id
        };
        persist(
            library,
            job,
            document,
            ordinal,
            &Observation {
                page: 0,
                method: "docx-note".into(),
                raw_text: raw.clone(),
                blocks: vec![segment(
                    &key,
                    0,
                    0,
                    raw.len(),
                    Content::Markdown { text: md },
                )],
                visuals: vec![],
                findings: vec![],
            },
        )?;
        ordinal += 1;
    }
    Ok(())
}
