use super::*;
use scraper::{ElementRef, Html, Selector};
use std::path::PathBuf;

mod fragments;
use fragments::Fragments;

fn omitted(e: ElementRef<'_>) -> bool {
    matches!(
        e.value().name(),
        "script" | "style" | "template" | "noscript"
    )
}

const MANAGED_DIRS: [&str; 4] = ["assets", "originals", "engines", ".librarian-work"];

struct ImageRoots {
    source: PathBuf,
    managed: [PathBuf; MANAGED_DIRS.len()],
}

// The source tree can contain another library or start inside one. A folder
// named "assets" alone is common in ordinary HTML exports.
fn in_library_storage(path: &Path) -> bool {
    path.ancestors().skip(1).any(|dir| {
        dir.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                MANAGED_DIRS
                    .iter()
                    .any(|entry| name.eq_ignore_ascii_case(entry))
            })
            && dir.parent().is_some_and(|root| {
                root.join("library.sqlite3").is_file() || root.join("librarian.sqlite").is_file()
            })
    })
}

fn local_image(roots: Option<&ImageRoots>, src: &str) -> Option<image::DynamicImage> {
    let roots = roots?;
    if src.is_empty()
        || src.contains([':', '\\'])
        || !Path::new(src).components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
    {
        return None;
    }
    let requested = roots.source.join(src);
    let path = requested.canonicalize().ok()?;
    if !path.starts_with(&roots.source)
        || roots.managed.iter().any(|dir| path.starts_with(dir))
        || !path.is_file()
        || in_library_storage(&path)
        || (requested != path && in_library_storage(&requested))
    {
        return None;
    }
    image::open(path).ok()
}

fn push_block(blocks: &mut Vec<Segment>, id: &str, len: usize, content: Content) {
    let mut block = segment(id, 0, 0, len, content);
    if !blocks.is_empty() {
        block.id.push_str(&format!(":{}", blocks.len()));
    }
    blocks.push(block);
}

fn figure_text(blocks: &mut Vec<Segment>, id: &str, len: usize, text: &mut String) {
    if !text.trim().is_empty() {
        push_block(
            blocks,
            id,
            len,
            Content::Prose {
                text: text.trim().into(),
            },
        );
    }
    text.clear();
}

fn inner_text(element: ElementRef<'_>) -> String {
    element
        .text()
        .collect::<Vec<_>>()
        .join("")
        .trim()
        .to_owned()
}

fn decorative_img(e: ElementRef<'_>) -> bool {
    e.attr("alt") == Some("")
        || matches!(e.attr("role"), Some("presentation" | "none"))
        || e.attr("aria-hidden") == Some("true")
}

fn img_label(e: ElementRef<'_>) -> Option<String> {
    if decorative_img(e) {
        return None;
    }
    e.attr("alt")
        .or_else(|| e.attr("aria-label"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn cell_text(cell: ElementRef<'_>) -> String {
    let mut out = String::new();
    for node in cell.descendants() {
        if node
            .ancestors()
            .any(|a| ElementRef::wrap(a).is_some_and(omitted))
        {
            continue;
        }
        if let Some(t) = node.value().as_text() {
            out.push_str(t);
        } else if let Some(e) = ElementRef::wrap(node)
            && e.value().name() == "img"
            && let Some(label) = img_label(e)
        {
            if !out.is_empty() && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            out.push_str(&label);
        }
    }
    out.trim().to_owned()
}
fn escaped_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Keep the author's spoken alternative alongside the exact formula. When
/// the source supplies only MathML, preserve its notation as inert code.
fn labelled_math(e: ElementRef<'_>, display: bool) -> Option<String> {
    let label = e
        .attr("alttext")
        .or_else(|| e.attr("aria-label"))
        .filter(|s| !s.trim().is_empty())?;
    let annotation = e
        .select(&Selector::parse("annotation[encoding='application/x-tex']").unwrap())
        .next();
    let notation = if let Some(tex) = annotation.map(inner_text) {
        let fence = if display { "$$" } else { "$" };
        if tex.contains(fence) || tex.contains('<') {
            format!("<code>{}</code>", escaped_html(&tex))
        } else {
            format!("{fence}{tex}{fence}")
        }
    } else {
        format!("<code>{}</code>", escaped_html(&e.html()))
    };
    Some(format!(
        "<span role=\"math\" aria-label=\"{}\">{notation}</span>",
        escaped_html(label)
    ))
}

fn inline(
    node: ego_tree::NodeRef<'_, scraper::Node>,
    fragments: &Fragments,
    findings: &mut Vec<String>,
) -> String {
    let mut body = inline_body(node, fragments, findings);
    if let Some(e) = ElementRef::wrap(node)
        && e.value().name() != "img"
        && !fragments.anchor(e).is_empty()
    {
        let at = if e.value().name() == "li" {
            body.find(' ').map_or(0, |i| i + 1)
        } else {
            0
        };
        body.insert_str(at, fragments.anchor(e));
    }
    body
}

fn inline_body(
    node: ego_tree::NodeRef<'_, scraper::Node>,
    fragments: &Fragments,
    findings: &mut Vec<String>,
) -> String {
    if let Some(text) = node.value().as_text() {
        return text
            .chars()
            .flat_map(|c| {
                if "\\`*_{}[]<>#!|$~".contains(c) {
                    vec!['\\', c]
                } else {
                    vec![c]
                }
            })
            .collect();
    }
    let Some(e) = ElementRef::wrap(node) else {
        return String::new();
    };
    if matches!(
        e.value().name(),
        "script" | "style" | "template" | "noscript"
    ) {
        return String::new();
    }
    if e.value().name() == "math"
        && let Some(labelled) = labelled_math(e, false)
    {
        return labelled;
    }
    let inside = e
        .children()
        .map(|n| inline(n, fragments, findings))
        .collect::<String>();
    match e.value().name() {
        "ul" | "ol" => format!("\n{}\n", inside.trim()),
        "li" => {
            let parent = e.parent().and_then(ElementRef::wrap);
            let ordered = parent.is_some_and(|p| p.value().name() == "ol");
            let start = parent
                .and_then(|p| p.value().attr("start"))
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(1);
            let position = e
                .prev_siblings()
                .filter_map(ElementRef::wrap)
                .filter(|n| n.value().name() == "li")
                .count();
            let marker = if ordered {
                format!("{}.", start + position)
            } else {
                "-".into()
            };
            format!("\n{marker} {}", inside.trim().replace('\n', "\n    "))
        }
        "p" | "div" => format!("\n\n{}\n\n", inside.trim()),
        "math" => {
            if let Some(annotation) = e
                .select(&Selector::parse("annotation[encoding='application/x-tex']").unwrap())
                .next()
            {
                format!("${}$", inner_text(annotation))
            } else {
                inside
            }
        }
        "strong" | "b" => format!("**{inside}**"),
        "em" | "i" => format!("*{inside}*"),
        "del" | "s" => format!("~~{inside}~~"),
        "br" => "\n".into(),
        "code" => {
            let raw = inner_text(e);
            let fence = "`".repeat(1 + raw.split(|c| c != '`').map(str::len).max().unwrap_or(0));
            format!("{fence} {raw} {fence}")
        }
        "a" => {
            let href = e.value().attr("href").unwrap_or("");
            if let Some(key) = href.strip_prefix('#') {
                fragments.link(key, inside, findings)
            } else if href.starts_with('/')
                || href.starts_with("https://")
                || href.starts_with("http://")
                || href.starts_with("mailto:")
            {
                format!(
                    "[{inside}](<{}>)",
                    href.replace('>', "%3E").replace('<', "%3C")
                )
            } else {
                inside
            }
        }
        _ => inside,
    }
}

pub(super) fn extract(
    library: &Library,
    job: i64,
    document: &str,
    path: &Path,
    config: &Config,
) -> Result<()> {
    let source_path = PathBuf::from(library.job(job)?.source);
    let image_roots =
        if library.gui() || crate::pipeline::selected::Source::load(library, job)?.is_some() {
            None
        } else {
            Some(ImageRoots {
                source: source_path
                    .parent()
                    .unwrap_or(Path::new("."))
                    .canonicalize()?,
                managed: MANAGED_DIRS.map(|name| {
                    let dir = library.root.join(name);
                    dir.canonicalize().unwrap_or(dir)
                }),
            })
        };
    let source = bounded_read(path, 32 * 1024 * 1024)?;
    let doc = Html::parse_document(&source);
    let root = doc
        .select(&Selector::parse("body").unwrap())
        .next()
        .unwrap_or_else(|| doc.root_element());
    let mut ordinal = 0;
    let mut consumed = std::collections::BTreeSet::new();
    let fragments = Fragments::collect(root);
    for node in root.descendants() {
        let is_image = ElementRef::wrap(node).is_some_and(|e| e.value().name() == "img");
        if node.ancestors().any(|a| {
            (consumed.contains(&a.id())
                && !(is_image
                    && ElementRef::wrap(a)
                        .is_some_and(|e| !matches!(e.value().name(), "figure" | "table"))))
                || ElementRef::wrap(a).is_some_and(|a| {
                    matches!(
                        a.value().name(),
                        "script" | "style" | "template" | "noscript"
                    )
                })
        }) {
            continue;
        }
        let Some(e) = ElementRef::wrap(node) else {
            if let Some(text) = node
                .value()
                .as_text()
                .map(|t| t.trim())
                .filter(|t| !t.is_empty())
            {
                let id = format!("html-{ordinal}");
                persist(
                    library,
                    job,
                    document,
                    ordinal,
                    &Observation {
                        page: 0,
                        method: "html-text".into(),
                        raw_text: text.into(),
                        blocks: vec![segment(
                            &id,
                            0,
                            0,
                            text.len(),
                            Content::Prose { text: text.into() },
                        )],
                        visuals: vec![],
                        findings: vec![],
                    },
                )?;
                ordinal += 1;
            }
            continue;
        };
        let name = e.value().name();
        let anchor = fragments.anchor(e);
        let block = matches!(
            name,
            "h1" | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "p"
                | "li"
                | "pre"
                | "table"
                | "img"
                | "math"
                | "blockquote"
                | "figure"
                | "ul"
                | "ol"
        ) || (name == "a"
            && e.attr("href").is_some_and(|h| h.starts_with('#'))
            && !e
                .descendants()
                .filter_map(ElementRef::wrap)
                .any(|n| matches!(n.value().name(), "figure" | "table" | "pre")));
        if !block && anchor.is_empty() {
            continue;
        }
        let raw = if block { inner_text(e) } else { String::new() };
        let id = format!("html-{ordinal}");
        let mut blocks = Vec::new();
        let mut visuals = Vec::new();
        let mut findings = Vec::new();
        let mut grid = None;
        if !anchor.is_empty() {
            push_block(
                &mut blocks,
                &id,
                0,
                Content::Markdown {
                    text: anchor.into(),
                },
            );
        }
        let content = match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name.as_bytes()[1] - b'0';
                if e.descendants()
                    .skip(1)
                    .filter_map(ElementRef::wrap)
                    .any(|n| !fragments.anchor(n).is_empty() || n.value().name() == "a")
                {
                    let text = e
                        .children()
                        .map(|n| inline(n, &fragments, &mut findings))
                        .collect::<String>();
                    Some(Content::MarkdownProse {
                        text: format!(
                            "{} {}",
                            "#".repeat(level as usize),
                            text.replace(['\r', '\n'], " ")
                        ),
                    })
                } else {
                    Some(Content::Heading {
                        level,
                        text: raw.clone(),
                    })
                }
            }
            "a" | "p" | "li" | "ul" | "ol" | "blockquote" if block => {
                let mut md = if matches!(name, "a" | "li" | "ul" | "ol") {
                    inline_body(*e, &fragments, &mut findings)
                } else {
                    e.children()
                        .map(|n| inline(n, &fragments, &mut findings))
                        .collect::<String>()
                };
                if name == "blockquote" {
                    md = format!("> {}", md.replace('\n', "\n> "));
                }
                Some(Content::MarkdownProse { text: md })
            }
            "pre" => {
                let code = e.select(&Selector::parse("code").unwrap()).next();
                let language = code
                    .and_then(|c| c.value().attr("class"))
                    .and_then(|c| {
                        c.split_whitespace()
                            .find_map(|s| s.strip_prefix("language-"))
                    })
                    .unwrap_or("")
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || "_+.-".contains(*c))
                    .collect();
                Some(Content::Code {
                    language,
                    text: e.text().collect::<String>(),
                })
            }
            "table" => {
                let mut cells = Vec::new();
                let mut occupied = std::collections::BTreeSet::new();
                let mut rows = 0;
                let mut height = 0;
                let mut columns = 0;
                let mut col_headers: std::collections::BTreeMap<u32, String> =
                    std::collections::BTreeMap::new();
                let mut icon_entries: Vec<crate::office::icon_conflicts::TableIconEntry> =
                    Vec::new();
                let mut icon_cache = std::collections::HashMap::new();
                let base_dir = image_roots.as_ref().map(|r| r.source.as_path());
                for row in e.select(&Selector::parse("tr").unwrap()).filter(|r| {
                    r.ancestors()
                        .filter_map(ElementRef::wrap)
                        .find(|n| n.value().name() == "table")
                        .is_some_and(|t| t.id() == e.id())
                }) {
                    let mut col = 0;
                    for cell in row
                        .children()
                        .filter_map(ElementRef::wrap)
                        .filter(|c| matches!(c.value().name(), "td" | "th"))
                    {
                        while occupied.contains(&(rows, col)) {
                            col += 1;
                        }
                        let rs = cell
                            .value()
                            .attr("rowspan")
                            .and_then(|s| s.parse::<u32>().ok())
                            .unwrap_or(1)
                            .clamp(1, 10000);
                        let cs = cell
                            .value()
                            .attr("colspan")
                            .and_then(|s| s.parse::<u32>().ok())
                            .unwrap_or(1)
                            .clamp(1, 1000);
                        height = height.max(rows + rs);
                        columns = columns.max(col + cs);
                        check_table_size("HTML", height, columns)?;
                        for r in rows..rows + rs {
                            for c in col..col + cs {
                                if !occupied.insert((r, c)) {
                                    bail!("HTML table contains overlapping cells");
                                }
                            }
                        }
                        let is_header = cell.value().name() == "th";
                        let text = cell_text(cell);
                        if is_header && cs == 1 {
                            col_headers.entry(col).or_insert_with(|| text.clone());
                        } else if !is_header && cs == 1 {
                            let imgs: Vec<(String, String)> = cell
                                .descendants()
                                .filter_map(ElementRef::wrap)
                                .filter(|n| n.value().name() == "img")
                                .filter_map(|n| {
                                    let label = img_label(n)?;
                                    let src = n.attr("src").or_else(|| n.attr("data-src"))?;
                                    Some((src.to_owned(), label))
                                })
                                .collect();
                            if imgs.len() == 1
                                && let Some(fp) =
                                    crate::office::icon_conflicts::fingerprint_html_src(
                                        base_dir,
                                        &imgs[0].0,
                                        &mut icon_cache,
                                    )
                            {
                                icon_entries.push(crate::office::icon_conflicts::TableIconEntry {
                                    row: rows,
                                    col,
                                    label: imgs[0].1.clone(),
                                    fingerprint: fp,
                                });
                            }
                        }
                        cells.push(Cell {
                            row: rows,
                            column: col,
                            row_span: rs,
                            column_span: cs,
                            header: is_header,
                            text,
                        });
                        col += cs;
                    }
                    rows += 1;
                }
                findings.extend(crate::office::icon_conflicts::detect_table_conflicts(
                    &icon_entries,
                    &col_headers,
                ));
                rows = rows.max(height);
                check_table_size("HTML", rows, columns)?;
                // Ragged HTML rows have explicit empty cells; preserve that structure.
                let mut original = OriginalGrid::default();
                for r in 0..rows {
                    for c in 0..columns {
                        if !occupied.contains(&(r, c)) {
                            original.padding.push(r * columns + c);
                            cells.push(Cell {
                                row: r,
                                column: c,
                                row_span: 1,
                                column_span: 1,
                                header: false,
                                text: String::new(),
                            });
                        }
                    }
                }
                grid = Some(original);
                let caption = e
                    .select(&Selector::parse("caption").unwrap())
                    .next()
                    .map(inner_text)
                    .unwrap_or_default();
                if rows == 0 || columns == 0 {
                    None
                } else {
                    Some(Content::Table {
                        rows,
                        columns,
                        cells,
                        caption,
                    })
                }
            }
            "math" => {
                if let Some(text) = labelled_math(e, true) {
                    Some(Content::Markdown { text })
                } else if let Some(annotation) = e
                    .select(&Selector::parse("annotation[encoding='application/x-tex']").unwrap())
                    .next()
                {
                    Some(Content::Equation {
                        tex: inner_text(annotation),
                    })
                } else {
                    findings.push(
                        "MathML retained as source text; symbolic conversion requires review"
                            .into(),
                    );
                    Some(Content::Prose { text: raw.clone() })
                }
            }
            "img" | "figure" => {
                let mut panel = 0;
                let mut missing = 0;
                let mut text = String::new();
                let mut caption = None;
                let single = e
                    .descendants()
                    .filter_map(ElementRef::wrap)
                    .filter(|n| n.value().name() == "img")
                    .take(2)
                    .count()
                    == 1;
                for child in e.descendants() {
                    if child.ancestors().take_while(|n| n.id() != e.id()).any(|n| {
                        Some(n.id()) == caption || ElementRef::wrap(n).is_some_and(omitted)
                    }) {
                        continue;
                    }
                    let Some(item) = ElementRef::wrap(child) else {
                        if let Some(t) = child.value().as_text() {
                            text.push_str(t);
                        }
                        continue;
                    };
                    let tag = item.value().name();
                    let target = if item.id() == e.id() {
                        ""
                    } else {
                        fragments.anchor(item)
                    };
                    if !target.is_empty() || matches!(tag, "img" | "figcaption" | "p" | "br") {
                        figure_text(&mut blocks, &id, raw.len(), &mut text);
                    }
                    if !target.is_empty() {
                        push_block(
                            &mut blocks,
                            &id,
                            0,
                            Content::Markdown {
                                text: target.into(),
                            },
                        );
                    }
                    if tag == "figcaption"
                        && !item
                            .descendants()
                            .filter_map(ElementRef::wrap)
                            .any(|n| n.value().name() == "img")
                    {
                        caption = Some(item.id());
                        if single
                            && item.children().all(|n| n.value().as_text().is_some())
                            && let Some(Segment {
                                content: Content::Figure { caption, .. },
                                ..
                            }) = blocks.last_mut()
                            && caption.is_empty()
                        {
                            *caption = inner_text(item);
                            continue;
                        }
                        let md = inline_body(*item, &fragments, &mut findings);
                        if !md.trim().is_empty() {
                            push_block(
                                &mut blocks,
                                &id,
                                raw.len(),
                                Content::MarkdownProse { text: md },
                            );
                        }
                        continue;
                    }
                    if tag != "img" || decorative_img(item) {
                        continue;
                    }
                    panel += 1;
                    let alt = item.attr("alt").unwrap_or_default().to_owned();
                    let src = item
                        .attr("src")
                        .or_else(|| item.attr("data-src"))
                        .unwrap_or_default();
                    let content = if let Some(image) = local_image(image_roots.as_ref(), src) {
                        let asset = save_image(library, &image)?;
                        visuals.push(Visual {
                            asset: asset.clone(),
                            purpose: "figure".into(),
                            replace_page: false,
                            after_block: blocks.len(),
                        });
                        Content::Figure {
                            asset: format!("assets/{asset}"),
                            alt,
                            caption: String::new(),
                            description: String::new(),
                        }
                    } else {
                        missing += 1;
                        Content::Prose {
                            text: format!("[Image {panel} unavailable: {alt}]"),
                        }
                    };
                    push_block(&mut blocks, &id, raw.len(), content);
                }
                figure_text(&mut blocks, &id, raw.len(), &mut text);
                if missing > 0 {
                    findings.push(format!("HTML image availability: {missing} of {panel} unavailable locally or unreadable"));
                }
                None
            }
            _ => None,
        };
        if let Some(content) = content
            && (!content.searchable_text().is_empty() || matches!(content, Content::Figure { .. }))
        {
            push_block(&mut blocks, &id, raw.len(), content);
        }
        if block {
            consumed.insert(e.id());
        }
        if blocks.is_empty() && visuals.is_empty() {
            continue;
        }
        for b in &mut blocks {
            b.findings.extend(findings.clone());
        }
        persist_with_grid(
            library,
            job,
            document,
            ordinal,
            &Observation {
                page: 0,
                method: "html-dom".into(),
                raw_text: raw,
                blocks,
                visuals,
                findings,
            },
            grid,
        )?;
        ordinal += 1;
    }
    if ordinal == 0 {
        let text = inner_text(root);
        if text.is_empty() {
            bail!("HTML contains no readable content");
        }
        persist(
            library,
            job,
            document,
            0,
            &Observation {
                page: 0,
                method: "html-text-fallback".into(),
                blocks: plain_blocks(&text, "html-body", 0, config.processing.chunk_bytes),
                raw_text: text,
                visuals: vec![],
                findings: vec!["HTML structure required a whole-body text fallback".into()],
            },
        )?;
    }
    Ok(())
}
