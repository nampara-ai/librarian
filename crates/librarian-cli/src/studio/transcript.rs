//! Single-use interchange for editors. Never updates a library or retains a
//! project beside the finished note. The source PDF remains the authority.
use super::{LocalReader, Ocr, emit, import_worker};
use anyhow::{Context, Result, ensure};
use clap::Args;
use librarian_core::studio::{Edition, text_markdown};
use librarian_native::studio::{Import, ImportCancelled, Project};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const LIMIT: usize = 4 << 20;

#[derive(Args)]
pub struct Transcript {
    /// One regular local PDF.
    source: PathBuf,
    /// New .md file in an existing directory (up to 4 MiB).
    #[arg(short, long)]
    output: PathBuf,
    /// Local recognition. Off preserves the existing layer.
    #[arg(long, value_enum, default_value_t=Ocr::Off)]
    ocr: Ocr,
    /// Require a local OCR engine when additional recognition is enabled.
    #[arg(long, value_enum)]
    reader: Option<LocalReader>,
}

impl Transcript {
    pub(super) async fn run(self, root: &Path) -> Result<u8> {
        let root = root.to_owned();
        let receipt = import_worker(move |stop| self.write(&root, stop)).await?;
        emit(&receipt)?;
        Ok(0)
    }

    fn write(self, root: &Path, stop: &AtomicBool) -> Result<Value> {
        ensure!(
            self.reader.is_none() || !matches!(self.ocr, Ocr::Off),
            "Choose --ocr missing, --ocr all or --ocr scan to use a reader"
        );
        ensure!(
            self.source.symlink_metadata()?.is_file(),
            "Choose one regular PDF"
        );
        ensure!(
            self.output
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md")),
            "Choose a new .md file"
        );
        let parent = self
            .output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        ensure!(
            parent.symlink_metadata()?.is_dir(),
            "Choose an existing output directory"
        );
        let parent = parent.canonicalize()?;
        let output = parent.join(self.output.file_name().context("Missing filename")?);
        match fs::symlink_metadata(&output) {
            Ok(_) => anyhow::bail!("The transcript destination is already in use"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let scratch = builder.prefix(".studio-transcript-").tempdir_in(&parent)?;
        let project_path = scratch.path().join("book.librarian");
        let report = Import {
            source: &self.source,
            output: &project_path,
            library: root,
            pdfium: None,
            ocr: self.ocr.mode(),
        }
        .run_with_stop(
            self.reader.unwrap_or(LocalReader::Auto).engine(),
            stop,
            |_, _| Ok(()),
        )?;
        let project = Project::open(&project_path)?;
        ensure!(
            project.version.revision == report.version.revision,
            "Imported project changed"
        );
        project.check_publication_at(Some(root), false, |_| {
            ensure!(!stop.load(Ordering::Acquire), ImportCancelled);
            Ok(())
        })?;
        let markdown = text_markdown(&project.map, Edition::Transcript, |_| true);
        ensure!(
            markdown.len() <= LIMIT,
            "Transcript exceeds 4 MiB. Use rip to keep an editable project."
        );
        // The renderer escapes prose and creates one marker for every page,
        // including blank pages. Literal code can also contain comment openers.
        // Never let an imported string impersonate a page in an editor.
        ensure!(
            report.pages > 0 && markdown.matches("<!--").count() == report.pages,
            "Ambiguous page markers in transcript. Use rip to inspect the original blocks."
        );
        let receipt = json!({
            "source_blake3": project.version.source_blake3,
            "pages": report.pages,
            "bytes": markdown.len(),
            "blocks": report.blocks,
            "pixels_only": project.pixels_only(),
            "pages_needing_ocr": project.pending_ocr_pages(),
            "local_ocr_pages": report.local_ocr_pages,
            "reader": report.reader,
        });
        drop(project);
        scratch
            .close()
            .context("Cannot remove private transcript workspace")?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(markdown.as_bytes())?;
        file.as_file().sync_all()?;
        ensure!(!stop.load(Ordering::Acquire), ImportCancelled);
        file.persist_noclobber(output)
            .context("Cannot publish new transcript")?;
        Ok(receipt)
    }
}
