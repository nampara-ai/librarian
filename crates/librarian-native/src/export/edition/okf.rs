use super::{Edition, copy_assets, publish_unique, same_file, sync_dir};
use crate::export::file_digest;
use anyhow::{Context, Result};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

pub(super) fn publish(
    base: &Path,
    edition: &Edition<'_>,
    body: &str,
    assets: BTreeSet<String>,
) -> Result<std::path::PathBuf> {
    let parent = base.parent().context("Missing bundle destination")?;
    let mut staged = tempfile::Builder::new()
        .prefix(".librarian-okf-")
        .tempdir_in(parent)?;
    let source = Path::new(&edition.state.source);
    let metadata = &edition.metadata;
    let job = edition.state.id;
    let title = if metadata.title.trim().is_empty() {
        source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled")
    } else {
        metadata.title.as_str()
    };
    let title_label = label(title);
    let mut directory = staged.path().to_owned();
    let mut index = "---\nokf_version: \"0.1\"\n---\n\n# Librarian Knowledge Bundle\n".to_owned();
    let config = edition.library.config(job)?;
    let code = metadata.class_code.trim();
    for level in levels(code) {
        let title = config
            .taxonomy
            .get(&level)
            .map(String::as_str)
            .unwrap_or(&level);
        let segment = if level == title {
            slug(&level)
        } else {
            format!("{}-{}", slug(&level), slug(title))
        };
        // Prefix non-numeric taxonomy codes so user-defined codes remain valid
        // directory names even on Windows (CON, AUX and the other device names).
        let segment = if segment.starts_with(|c: char| c.is_ascii_digit()) {
            segment
        } else {
            format!("class-{segment}")
        };
        index.push_str(&format!(
            "\n## Sections\n\n- [{}]({segment}/index.md)\n",
            label(title)
        ));
        write(&directory.join("index.md"), &index)?;
        let next = directory.join(segment);
        fs::create_dir(&next)?;
        sync_dir(&directory)?;
        directory = next;
        index = format!("# {}\n", label(title));
    }
    let concept = format!("edition-{}.md", slug(title));
    index.push_str(&format!("\n## Concepts\n\n- [{title_label}]({concept})\n"));
    write(&directory.join("index.md"), &index)?;

    let timestamp: String = edition.library.db.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', updated, 'unixepoch') FROM jobs WHERE id=?",
        [job],
        |r| r.get(0),
    )?;
    let mut fields = json!({
        "type": kind(source), "title": title,
        "resource": format!("urn:librarian:doc:{}", edition.state.document.as_deref().context("Missing document identity")?),
        "timestamp": timestamp, "edition": job,
        "source_filename": source.file_name().unwrap_or_default().to_string_lossy(),
    });
    if !metadata.tags.is_empty() {
        fields["tags"] = json!(metadata.tags);
    }
    if !code.is_empty() {
        fields["dewey_code"] = json!(code);
        if let Some(name) = config.taxonomy.get(code) {
            fields["dewey_label"] = json!(name);
        }
    }
    let summary = metadata
        .summary
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut synopsis = String::new();
    if !summary.is_empty() {
        fields["description"] = json!(summary);
        synopsis = format!("> {summary}\n\n");
    }
    // Quote string values, including dates and numeric-looking classifications,
    // so YAML 1.1 and 1.2 readers agree on their types.
    let mut frontmatter = String::new();
    for (key, value) in fields.as_object().context("Expected OKF metadata fields")? {
        use std::fmt::Write;
        writeln!(frontmatter, "{key}: {value}")?;
    }
    write(
        &directory.join(concept),
        &format!("---\n{frontmatter}---\n\n{synopsis}{body}"),
    )?;
    let source = staged.path().to_owned();
    publish_unique(
        base,
        |path| same_tree(&source, path, &directory, edition, &assets),
        |path| {
            // Reaching this point means that no existing bundle matched.
            // A racing publisher can win the name. A retry can reuse the
            // same private images or compare the now complete staged tree.
            copy_assets(edition.library, &directory, assets.clone(), || Ok(()))
                .map_err(io::Error::other)?;
            sync_dir(&directory).map_err(io::Error::other)?;
            publish_directory(&source, path)?;
            staged.disable_cleanup(true);
            Ok(())
        },
    )
}

fn kind(source: &Path) -> &'static str {
    match source
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" => "PDF Document",
        "doc" | "docx" => "Word Document",
        "md" | "markdown" => "Markdown Document",
        "txt" => "Text Document",
        "srt" | "vtt" => "Transcript",
        "png" | "jpg" | "jpeg" | "tif" | "tiff" | "bmp" | "webp" => "Scanned Image",
        _ => "Document",
    }
}

fn slug(value: &str) -> String {
    let mut result = String::new();
    for c in value.chars() {
        if c.is_ascii_alphanumeric() {
            result.push(c.to_ascii_lowercase());
        } else if !result.is_empty() && !result.ends_with('-') {
            result.push('-');
        }
        if result.len() >= 64 {
            break;
        }
    }
    let trimmed = result.trim_end_matches('-');
    if trimmed.is_empty() {
        "document".into()
    } else {
        trimmed.to_owned()
    }
}

fn label(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

fn levels(code: &str) -> Vec<String> {
    if code.is_empty() {
        return vec!["unclassified".into()];
    }
    let mut levels = Vec::new();
    let digits: String = code
        .chars()
        .take_while(char::is_ascii_digit)
        .take(3)
        .collect();
    for i in 1..=digits.len() {
        levels.push(format!("{:0<3}", &digits[..i]));
    }
    levels.push(code.to_owned());
    levels.dedup();
    levels
}

fn write(path: &Path, value: &str) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(value.as_bytes())?;
    file.sync_all()
}

fn same_tree(
    staged: &Path,
    path: &Path,
    leaf: &Path,
    edition: &Edition<'_>,
    assets: &BTreeSet<String>,
) -> Result<bool> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Ok(false);
    }
    let entries = |dir: &Path| {
        fs::read_dir(dir)?
            .map(|e| {
                let e = e?;
                Ok((e.file_name(), e.file_type()?))
            })
            .collect::<io::Result<BTreeMap<_, _>>>()
    };
    let expected = entries(staged)?;
    let mut existing = entries(path)?;
    let asset_name = std::ffi::OsStr::new("assets");
    let virtual_assets = staged == leaf && !assets.is_empty() && !expected.contains_key(asset_name);
    if virtual_assets && !existing.remove(asset_name).is_some_and(|ty| ty.is_dir()) {
        return Ok(false);
    }
    if expected.keys().ne(existing.keys()) {
        return Ok(false);
    }
    for (name, ty) in expected {
        let actual = existing[&name];
        let src = staged.join(&name);
        let dst = path.join(&name);
        if ty != actual
            || (ty.is_dir() && !same_tree(&src, &dst, leaf, edition, assets)?)
            || (ty.is_file() && !same_file(&dst, &file_digest(&src)?)?)
        {
            return Ok(false);
        }
    }
    if virtual_assets
        && !super::assets::same_assets(edition.library, &path.join(asset_name), assets)?
    {
        return Ok(false);
    }
    sync_dir(path)?;
    Ok(true)
}

pub(crate) fn publish_directory(staged: &Path, path: &Path) -> io::Result<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        use rustix::io::Errno;
        match renameat_with(CWD, staged, CWD, path, RenameFlags::NOREPLACE) {
            Ok(()) => return Ok(()),
            Err(e)
                if [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS, Errno::INVAL].contains(&e) => {}
            Err(e) => return Err(e.into()),
        }
    }
    #[cfg(windows)]
    {
        // MoveFileEx cannot replace an existing directory.
        fs::rename(staged, path)
    }
    #[cfg(not(windows))]
    {
        // exFAT on macOS lacks RENAME_EXCL. Reserve this name exclusively,
        // then rename the complete tree over our own empty directory. POSIX
        // refuses this rename if another writer has populated the directory.
        fs::create_dir(path)?;
        if let Err(e) = fs::rename(staged, path) {
            let _ = fs::remove_dir(path);
            return Err(e);
        }
        Ok(())
    }
}
