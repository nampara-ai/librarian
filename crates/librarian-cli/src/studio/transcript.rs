//! Single-use interchange for editors. Never updates a library or retains a
//! project beside the finished note. The source PDF remains the authority.
use super::{LocalReader, Ocr, emit, job_worker};
use anyhow::{Context, Result, ensure};
use clap::Args;
use librarian_native::studio::{Import, ImportCancelled};
use serde_json::Value;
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
    /// Installed Tesseract packs in priority order, e.g. mar+eng. Requires --reader tesseract.
    #[arg(long, requires="reader", value_name="PACKS", hide=librarian_native::studio::restricted())]
    ocr_language: Option<librarian_core::studio::TesseractLanguages>,
    /// Stop before writing if an included text block or table cell contains U+FFFD.
    #[arg(long)]
    fail_on_replacement: bool,
    /// Include source chart evidence for this page in the JSON receipt. Repeat for more pages.
    #[cfg(feature = "chart-evidence")]
    #[arg(long = "chart-page", value_name = "PAGE", value_parser = clap::value_parser!(u32).range(1..))]
    chart_pages: Vec<u32>,
    /// Include unverified associations and estimates only in the receipt.
    #[cfg(feature = "chart-evidence")]
    #[arg(long, requires = "chart_pages")]
    experimental_series: bool,
}

#[derive(serde::Serialize)]
struct Receipt {
    #[serde(flatten)]
    transcript: Value,
    #[cfg(feature = "chart-evidence")]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    chart_reports: Vec<librarian_native::studio::ChartReport>,
}

impl Transcript {
    pub(super) async fn run(self, root: &Path) -> Result<u8> {
        let root = root.to_owned();
        let receipt = job_worker(move |stop| self.write(&root, stop)).await?;
        emit(&receipt)?;
        Ok(0)
    }

    fn write(self, root: &Path, stop: &AtomicBool) -> Result<Receipt> {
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
        librarian_native::studio::check_output_folder(&parent)?;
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
        let job = Import {
            source: &self.source,
            output: &project_path,
            library: root,
            pdfium: None,
            ocr: self.ocr.mode(),
        };
        let engine = self
            .reader
            .unwrap_or(LocalReader::Auto)
            .with_language(self.ocr_language)?;
        #[cfg(feature = "chart-evidence")]
        let (report, chart_reports) =
            job.transcript_with_charts(engine, stop, &self.chart_pages, self.experimental_series)?;
        #[cfg(not(feature = "chart-evidence"))]
        let report = job.transcript(engine, stop)?;
        ensure!(
            !self.fail_on_replacement || report.replacement_character_pages.is_empty(),
            "{}",
            super::replacement_notice(&report.replacement_character_pages)
        );
        let markdown = report.markdown;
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
        let receipt = Receipt {
            transcript: report.receipt,
            #[cfg(feature = "chart-evidence")]
            chart_reports,
        };
        scratch
            .close()
            .context("Cannot remove private transcript workspace")?;
        librarian_native::studio::check_output_folder(&parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(markdown.as_bytes())?;
        file.as_file().sync_all()?;
        ensure!(!stop.load(Ordering::Acquire), ImportCancelled);
        file.persist_noclobber(output)
            .context("Cannot publish new transcript")?;
        Ok(receipt)
    }
}
